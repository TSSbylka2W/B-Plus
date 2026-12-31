use crate::brain_distill::{DistillConfig, DistillExample};
use crate::brain_distill_eval::{LogitSource, advance, best_other, pre_key};
use crate::brain_model::BrainModel;
use crate::gpu_brain::BrainOp;
use crate::u32_to_usize;
use std::collections::{BTreeMap, BTreeSet};

fn deposit(ops: &mut BTreeMap<(usize, usize), i32>, key: (usize, usize), delta: i32) {
    if delta == 0 {
        return;
    }
    let slot = ops.entry(key).or_insert(0);
    *slot = slot.saturating_add(delta);
}

fn accumulate_example(
    source: &LogitSource<'_>,
    model: &BrainModel,
    vocab: usize,
    example: &DistillExample,
    config: &DistillConfig,
    ops: &mut BTreeMap<(usize, usize), i32>,
) {
    let n = model.shape.neurons;
    if n == 0 {
        return;
    }
    let layers = model.response_layers();
    let cells = n.saturating_mul(n);
    let mut logits = source.base(&example.prompt, vocab);
    if logits.len() != vocab {
        return;
    }
    let mut pre_keys: BTreeSet<usize> = BTreeSet::new();
    for (position, &token) in example.prompt.iter().enumerate() {
        pre_keys.insert(pre_key(token, position, n));
    }
    let magnitude = config.learning_rate.clamp(1, config.max_delta.max(1));
    for (index, &target) in example.response.iter().enumerate() {
        let target_index = u32_to_usize(target);
        let Some(&target_logit) = logits.get(target_index) else {
            break;
        };
        let (competitor, competitor_logit) = best_other(&logits, target);
        let gap = target_logit.saturating_sub(competitor_logit);
        if gap < config.margin {
            let target_post = target_index % n;
            let competitor_post = competitor % n;
            for &pre in &pre_keys {
                for &layer in &layers {
                    let row = layer
                        .saturating_mul(cells)
                        .saturating_add(pre.saturating_mul(n));
                    deposit(ops, (layer, row.saturating_add(target_post)), magnitude);
                    deposit(ops, (layer, row.saturating_add(competitor_post)), -magnitude);
                }
            }
        }
        let position = example.prompt.len().saturating_add(index);
        let row = source.row(target, position, vocab);
        advance(&mut logits, row);
        pre_keys.insert(pre_key(target, position, n));
    }
}

fn into_brain_ops(ops: BTreeMap<(usize, usize), i32>, limit: i32) -> Vec<BrainOp> {
    let bound = limit.max(1);
    ops.into_iter()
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

pub(crate) fn collect_epoch_ops(
    model: &BrainModel,
    vocab: usize,
    examples: &[DistillExample],
    config: &DistillConfig,
) -> Vec<BrainOp> {
    let source = LogitSource::new(model, vocab);
    let mut ops = BTreeMap::new();
    for example in examples {
        accumulate_example(&source, model, vocab, example, config, &mut ops);
    }
    into_brain_ops(ops, config.max_delta)
}
