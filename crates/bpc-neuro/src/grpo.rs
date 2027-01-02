use crate::brain_distill_eval::{LogitSource, best_other, pre_key};
use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::gpu_brain::{BrainOp, train_brain};
use crate::u32_to_usize;
use std::collections::BTreeMap;

pub const GROUP_SIZE: usize = 32;
pub const BPLUS_GROUP_SIZE: usize = 16;
pub const STUB_REWARD_MILLI: i32 = -1000;
pub const COMPILE_CLEAN_REWARD_MILLI: i32 = 500;
pub const TESTS_REWARD_MILLI: i32 = 2000;
const MARGIN: i64 = 32;
const MAX_LAYERS: usize = 4;
const CONTEXT_WINDOW: usize = 8;

#[derive(Clone, Debug, Default)]
pub struct GrpoSample {
    pub source: String,
    pub reward_milli: i32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GrpoReport {
    pub group: usize,
    pub mean_reward_milli: i32,
    pub advantage_sum: i64,
    pub ops: usize,
    pub updates: usize,
    pub backend: String,
}

fn deposit(map: &mut BTreeMap<(usize, usize), i32>, key: (usize, usize), delta: i32) {
    if delta == 0 {
        return;
    }
    let entry = map.entry(key).or_insert(0);
    *entry = entry.saturating_add(delta);
}

pub fn dense_reward_milli(stub: bool, compile_clean: bool, passed_ratio_milli: i32) -> i32 {
    if stub {
        return STUB_REWARD_MILLI;
    }
    if !compile_clean {
        return -COMPILE_CLEAN_REWARD_MILLI;
    }
    let ratio = i64::from(passed_ratio_milli.clamp(0, 1000));
    let spread = i64::from(TESTS_REWARD_MILLI.saturating_sub(COMPILE_CLEAN_REWARD_MILLI));
    let value = i64::from(COMPILE_CLEAN_REWARD_MILLI).saturating_add(spread * ratio / 1000);
    i32::try_from(value).unwrap_or(TESTS_REWARD_MILLI)
}

#[derive(Clone, Copy)]
pub enum RewardMode {
    Stub,
    Normal,
}

#[derive(Clone, Copy)]
pub struct RewardSignals {
    pub mode: RewardMode,
    pub syntax_clean: bool,
    pub typecheck_clean: bool,
    pub solved: bool,
}

pub fn granular_reward_milli(
    signals: RewardSignals,
    passed_ratio_milli: i32,
    params_used: usize,
    structure_hits: usize,
) -> i32 {
    let RewardSignals {
        mode,
        syntax_clean,
        typecheck_clean,
        solved,
    } = signals;
    let base = match mode {
        RewardMode::Stub => STUB_REWARD_MILLI,
        RewardMode::Normal => -COMPILE_CLEAN_REWARD_MILLI,
    };
    let used = i32::try_from(params_used).unwrap_or(0).clamp(0, 16) * 40;
    let hits = i32::try_from(structure_hits).unwrap_or(0).clamp(0, 16) * 25;
    let syntax = if syntax_clean { 80 } else { 0 };
    let types = if typecheck_clean { 150 } else { 0 };
    let ratio = i64::from(passed_ratio_milli.clamp(0, 1000));
    let asserts = i32::try_from(300_i64.saturating_mul(ratio) / 1000).unwrap_or(0);
    let winner = if solved { 1000 } else { 0 };
    let value = i64::from(base)
        .saturating_add(i64::from(used))
        .saturating_add(i64::from(hits))
        .saturating_add(i64::from(syntax))
        .saturating_add(i64::from(types))
        .saturating_add(i64::from(asserts))
        .saturating_add(i64::from(winner));
    i32::try_from(value).unwrap_or(base)
}

pub fn group_advantages(rewards_milli: &[i32]) -> Vec<i32> {
    if rewards_milli.is_empty() {
        return Vec::new();
    }
    let sum: i64 = rewards_milli.iter().map(|&value| i64::from(value)).sum();
    let count = i64::try_from(rewards_milli.len()).unwrap_or(1).max(1);
    let mean = sum.div_euclid(count);
    rewards_milli
        .iter()
        .map(|&value| {
            let diff = i64::from(value).saturating_sub(mean);
            i32::try_from(diff).unwrap_or(0)
        })
        .collect()
}

fn update_layers(model: &BrainModel) -> Vec<usize> {
    let all = model.response_layers();
    let start = all.len().saturating_sub(MAX_LAYERS);
    all.get(start..).map_or_else(Vec::new, <[usize]>::to_vec)
}

pub fn source_tokens(tokenizer: &CodeTokenizer, prompt_tokens: &[u32], source: &str) -> Vec<u32> {
    let encoded = tokenizer.encode(source);
    let skip = encoded
        .iter()
        .zip(prompt_tokens)
        .take_while(|(l, r)| l == r)
        .count();
    encoded.into_iter().skip(skip).take(64).collect()
}

fn context_keys_start(prompt_tokens: &[u32], neurons: usize) -> Vec<usize> {
    let start = prompt_tokens.len().saturating_sub(CONTEXT_WINDOW);
    prompt_tokens
        .iter()
        .enumerate()
        .skip(start)
        .map(|(position, &token)| pre_key(token, position, neurons))
        .collect()
}

struct GrpoContext<'a> {
    prompt_tokens: &'a [u32],
    base: &'a [i64],
    model: &'a BrainModel,
    vocab: usize,
    layers: &'a [usize],
}

fn accumulate_tokens(
    tokens: &[u32],
    rows: &[i32],
    advantage: i32,
    context: &GrpoContext<'_>,
    map: &mut BTreeMap<(usize, usize), i32>,
) {
    let GrpoContext {
        prompt_tokens,
        base,
        model,
        vocab,
        layers,
    } = *context;
    let n = model.shape.neurons;
    if n == 0 || tokens.is_empty() || advantage == 0 || layers.is_empty() || base.len() != vocab {
        return;
    }
    let sign = advantage.signum();
    let magnitude = (advantage.abs() / 50).clamp(1, 8) * sign;
    let mut logits = base.to_vec();
    let prompt_len = prompt_tokens.len();
    let mut pre_keys = context_keys_start(prompt_tokens, n);
    for (index, &target) in tokens.iter().enumerate() {
        let row_start = index.saturating_mul(vocab);
        let Some(row) = rows.get(row_start..row_start.saturating_add(vocab)) else {
            break;
        };
        let target_index = u32_to_usize(target);
        let Some(&target_logit) = logits.get(target_index) else {
            break;
        };
        let (competitor, competitor_logit) = best_other(&logits, target);
        let gap = target_logit
            .saturating_sub(competitor_logit)
            .saturating_mul(i64::from(sign));
        if gap < MARGIN {
            let target_post = target_index % n;
            let competitor_post = competitor % n;
            for &pre in &pre_keys {
                for &layer in layers {
                    let row_index = pre.saturating_mul(n);
                    deposit(
                        map,
                        (layer, row_index.saturating_add(target_post)),
                        magnitude,
                    );
                    deposit(
                        map,
                        (layer, row_index.saturating_add(competitor_post)),
                        -magnitude,
                    );
                }
            }
        }
        for (slot, delta) in logits.iter_mut().zip(row.iter()) {
            *slot = slot.saturating_add(i64::from(*delta));
        }
        if pre_keys.len() >= CONTEXT_WINDOW {
            pre_keys.remove(0);
        }
        pre_keys.push(pre_key(target, prompt_len.saturating_add(index), n));
    }
}

fn into_ops(map: BTreeMap<(usize, usize), i32>, max_delta: i32) -> Vec<BrainOp> {
    let bound = max_delta.max(1);
    map.into_iter()
        .filter_map(|((layer, index), delta)| {
            let clamped = delta.clamp(-bound, bound);
            (clamped != 0).then_some(BrainOp {
                layer,
                index,
                delta: clamped,
            })
        })
        .collect()
}

pub fn grpo_update(
    model: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    prompt_tokens: &[u32],
    samples: &[GrpoSample],
    max_delta: i32,
) -> GrpoReport {
    let mut report = GrpoReport::default();
    let vocab = tokenizer.len();
    let n = model.shape.neurons;
    let group = samples.len().min(GROUP_SIZE);
    if group == 0 || vocab == 0 || n == 0 {
        return report;
    }
    let rewards: Vec<i32> = samples
        .iter()
        .take(group)
        .map(|sample| sample.reward_milli)
        .collect();
    let advantages = group_advantages(&rewards);
    let layers = update_layers(model);
    let total_reward: i64 = rewards.iter().map(|&value| i64::from(value)).sum();
    report.group = group;
    report.mean_reward_milli =
        i32::try_from(total_reward / i64::try_from(group).unwrap_or(1).max(1)).unwrap_or(0);
    let mut map = BTreeMap::new();
    let mut advantage_sum = 0_i64;
    {
        let logits_source = LogitSource::new(model, vocab);
        let token_lists: Vec<Vec<u32>> = samples
            .iter()
            .take(group)
            .map(|sample| source_tokens(tokenizer, prompt_tokens, &sample.source))
            .collect();
        let (base, rollout) =
            crate::grpo_rollout::rollout_batch(&logits_source, prompt_tokens, &token_lists, vocab);
        let context = GrpoContext {
            prompt_tokens,
            base: &base,
            model,
            vocab,
            layers: &layers,
        };
        for (index, advantage) in advantages.iter().copied().enumerate() {
            advantage_sum = advantage_sum.saturating_add(i64::from(advantage));
            let Some(tokens) = token_lists.get(index) else {
                continue;
            };
            let Some(&(begin, end)) = rollout.spans.get(index) else {
                continue;
            };
            let sample_rows = rollout
                .flat
                .get(begin.saturating_mul(vocab)..end.saturating_mul(vocab))
                .unwrap_or(&[]);
            accumulate_tokens(tokens, sample_rows, advantage, &context, &mut map);
        }
    }
    report.advantage_sum = advantage_sum;
    let ops = into_ops(map, max_delta);
    report.ops = ops.len();
    if ops.is_empty() {
        "no-ops".clone_into(&mut report.backend);
        return report;
    }
    if crate::grpo_batch::active() {
        crate::grpo_batch::accumulate(&ops);
        report.updates = ops.len();
        "deferred-batch".clone_into(&mut report.backend);
        return report;
    }
    let trained = train_brain(model, &ops);
    report.updates = trained.updates;
    report.backend = trained.backend;
    report
}

pub fn begin_batch() {
    crate::grpo_batch::begin();
}

pub fn flush_batch(model: &mut BrainModel, max_delta: i32) -> usize {
    crate::grpo_batch::flush(model, max_delta).updates
}

#[cfg(test)]
mod tests {
    use super::{
        COMPILE_CLEAN_REWARD_MILLI, STUB_REWARD_MILLI, TESTS_REWARD_MILLI, dense_reward_milli,
        group_advantages,
    };

    #[test]
    fn dense_reward_hits_stub_compile_and_full_test_levels() {
        assert_eq!(dense_reward_milli(true, true, 1000), STUB_REWARD_MILLI);
        assert_eq!(
            dense_reward_milli(false, true, 0),
            COMPILE_CLEAN_REWARD_MILLI
        );
        assert_eq!(dense_reward_milli(false, true, 1000), TESTS_REWARD_MILLI);
        assert_eq!(dense_reward_milli(false, true, 500), 1250);
    }

    #[test]
    fn advantages_centered_on_group_mean() {
        let advantages = group_advantages(&[-1000, 500, 2000, 2000]);
        let sum: i32 = advantages.iter().sum();
        assert_eq!(sum, 0);
        assert!(advantages[0] < 0);
        assert_eq!(advantages[3], 2000 - 875);
    }
}
