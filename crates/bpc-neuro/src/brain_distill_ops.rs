use crate::brain_distill::{
    DistillConfig, DistillExample, FIRST_TOKEN_BOOST_FACTOR, FIRST_TOKEN_BOOST_TOKENS,
};
use crate::brain_distill_eval::{advance, batch_logits, best_other, pre_key};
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
    model: &BrainModel,
    vocab: usize,
    example: &DistillExample,
    base: Vec<i64>,
    rows: Vec<Vec<i64>>,
    config: &DistillConfig,
    ops: &mut BTreeMap<(usize, usize), i32>,
) {
    let n = model.shape.neurons;
    if n == 0 {
        return;
    }
    let layers = model.response_layers();
    let mut logits = base;
    if logits.len() != vocab {
        return;
    }
    let mut pre_keys: BTreeSet<usize> = BTreeSet::new();
    for (position, &token) in example.prompt.iter().enumerate() {
        pre_keys.insert(pre_key(token, position, n));
    }
    let base = config.learning_rate.clamp(1, config.max_delta.max(1));
    let weight = example.weight.clamp(1, 8);
    for (index, (&target, row)) in example.response.iter().zip(rows).enumerate() {
        let target_index = u32_to_usize(target);
        let Some(&target_logit) = logits.get(target_index) else {
            break;
        };
        let (competitor, competitor_logit) = best_other(&logits, target);
        let gap = target_logit.saturating_sub(competitor_logit);
        if gap < config.margin {
            let boost = if index < FIRST_TOKEN_BOOST_TOKENS {
                FIRST_TOKEN_BOOST_FACTOR
            } else {
                1
            };
            let magnitude = base.saturating_mul(weight).saturating_mul(boost);
            let target_post = target_index % n;
            let competitor_post = competitor % n;
            for &pre in &pre_keys {
                for &layer in &layers {
                    let row = pre.saturating_mul(n);
                    deposit(ops, (layer, row.saturating_add(target_post)), magnitude);
                    deposit(
                        ops,
                        (layer, row.saturating_add(competitor_post)),
                        -magnitude,
                    );
                }
            }
        }
        let position = example.prompt.len().saturating_add(index);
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

pub fn collect_epoch_ops(
    model: &BrainModel,
    vocab: usize,
    examples: &[DistillExample],
    config: &DistillConfig,
) -> Vec<BrainOp> {
    let batch = batch_logits(model, vocab, examples);
    let mut ops = BTreeMap::new();
    for ((example, base), rows) in examples.iter().zip(batch.bases).zip(batch.rows) {
        accumulate_example(model, vocab, example, base, rows, config, &mut ops);
    }
    let max_weight = examples
        .iter()
        .map(|example| example.weight.clamp(1, 8))
        .max()
        .unwrap_or(1);
    let limit = config
        .max_delta
        .max(1)
        .saturating_mul(max_weight)
        .saturating_mul(FIRST_TOKEN_BOOST_FACTOR);
    into_brain_ops(ops, limit)
}
