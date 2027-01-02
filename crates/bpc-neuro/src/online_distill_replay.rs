use crate::brain_distill::{
    DistillConfig, DistillExample, FIRST_TOKEN_BOOST_FACTOR, FIRST_TOKEN_BOOST_TOKENS,
    encode_example_tokens,
};
use crate::brain_distill_eval::prepare_examples;
use crate::brain_distill_ops::collect_epoch_ops;
use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::gpu_brain::{BrainOp, collect_token_reward_ops, train_brain};
use crate::online_distill::OnlineDistillReport;
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};

fn cache() -> &'static Mutex<HashMap<u64, Vec<BrainOp>>> {
    static CACHE: OnceLock<Mutex<HashMap<u64, Vec<BrainOp>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cache_key(example: &DistillExample, phase: u8, epoch: usize) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    phase.hash(&mut hasher);
    epoch.hash(&mut hasher);
    example.weight.hash(&mut hasher);
    example.prompt.hash(&mut hasher);
    example.response.hash(&mut hasher);
    hasher.finish()
}

fn cached_or_collect<F>(key: u64, collect: F) -> Vec<BrainOp>
where
    F: FnOnce() -> Vec<BrainOp>,
{
    if let Ok(guard) = cache().lock()
        && let Some(ops) = guard.get(&key)
    {
        return ops.clone();
    }
    let ops = collect();
    if let Ok(mut guard) = cache().lock() {
        guard.insert(key, ops.clone());
    }
    ops
}

fn merge_ops(parts: &[Vec<BrainOp>], max_delta: i32) -> Vec<BrainOp> {
    let mut map: BTreeMap<(usize, usize), i32> = BTreeMap::new();
    for part in parts {
        for op in part {
            let slot = map.entry((op.layer, op.index)).or_insert(0);
            *slot = slot.saturating_add(op.delta);
        }
    }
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

fn response_rewards(len: usize) -> Vec<i32> {
    (0..len)
        .map(|index| {
            if index < FIRST_TOKEN_BOOST_TOKENS {
                800
            } else {
                200
            }
        })
        .collect()
}

fn encode_pairs(
    tokenizer: &CodeTokenizer,
    pairs: &[(Vec<u32>, String, i32)],
) -> Vec<DistillExample> {
    pairs
        .iter()
        .filter_map(|(tokens, source, weight)| {
            let mut example = encode_example_tokens(tokenizer, tokens, source)?;
            example.weight = (*weight).clamp(1, 8);
            Some(example)
        })
        .collect()
}

fn collect_teacher_epoch(
    brain: &BrainModel,
    vocab: usize,
    prepared: &[DistillExample],
    config: &DistillConfig,
    epoch: usize,
) -> Vec<BrainOp> {
    let parts: Vec<Vec<BrainOp>> = prepared
        .iter()
        .map(|example| {
            let key = cache_key(example, 0, epoch);
            cached_or_collect(key, || {
                collect_epoch_ops(brain, vocab, std::slice::from_ref(example), config)
            })
        })
        .collect();
    let max_weight = prepared
        .iter()
        .map(|example| example.weight.clamp(1, 8))
        .max()
        .unwrap_or(1);
    let limit = config
        .max_delta
        .max(1)
        .saturating_mul(max_weight)
        .saturating_mul(FIRST_TOKEN_BOOST_FACTOR);
    merge_ops(&parts, limit)
}

fn collect_stdp(
    brain: &BrainModel,
    examples: &[DistillExample],
    epochs: usize,
) -> Vec<BrainOp> {
    let mut out = Vec::new();
    for example in examples {
        let key = cache_key(example, 1, epochs);
        let part = cached_or_collect(key, || {
            let rewards = response_rewards(example.response.len());
            let mut ops = Vec::new();
            collect_token_reward_ops(
                brain,
                &example.prompt,
                &example.response,
                &rewards,
                &mut ops,
            );
            ops
        });
        out.extend(part);
    }
    out
}

pub fn distill_tokens_batch_weighted_cached(
    pairs: &[(Vec<u32>, String, i32)],
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    steps: usize,
) -> OnlineDistillReport {
    let examples = encode_pairs(tokenizer, pairs);
    if examples.is_empty() {
        return OnlineDistillReport::default();
    }
    let config = DistillConfig {
        epochs: steps.clamp(1, 5),
        ..DistillConfig::default()
    };
    let vocab = tokenizer.len();
    let prepared = prepare_examples(&examples, vocab);
    let mut report = OnlineDistillReport {
        paired: true,
        epochs: config.epochs,
        backend: "cpu-reference".to_owned(),
        ..OnlineDistillReport::default()
    };
    if prepared.is_empty() || vocab == 0 || brain.shape.neurons == 0 {
        return report;
    }
    for epoch in 0..config.epochs {
        let ops = collect_teacher_epoch(brain, vocab, &prepared, &config, epoch);
        if ops.is_empty() {
            break;
        }
        let trained = train_brain(brain, &ops);
        report.teacher_updates = report.teacher_updates.saturating_add(trained.updates);
        report.teacher_ops = report.teacher_ops.saturating_add(trained.ops);
        report.backend = trained.backend;
    }
    let stdp_ops = collect_stdp(brain, &examples, config.epochs);
    if !stdp_ops.is_empty() {
        report.stdp_updates = train_brain(brain, &stdp_ops).updates;
    }
    report
}
