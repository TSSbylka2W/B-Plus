use crate::brain_model::BrainModel;
use crate::snn_trainer_types::{WEIGHT_MAX, WEIGHT_MIN};

pub const GPU_LAYERS: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BrainOp {
    pub layer: usize,
    pub index: usize,
    pub delta: i32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BrainTrainReport {
    pub backend: String,
    pub updates: usize,
    pub spikes: u32,
    pub ops: usize,
}

pub fn train_cpu(model: &mut BrainModel, ops: &[BrainOp]) -> BrainTrainReport {
    let cells = model.shape.layer_len();
    let mut updates = 0_usize;
    let mut spikes = 0_u32;
    for op in ops {
        if op.delta == 0 || op.layer >= model.shape.layers || op.index >= cells {
            continue;
        }
        let base = op.layer.saturating_mul(cells).saturating_add(op.index);
        if let Some(slot) = model.weights.get_mut(base) {
            let balanced = i32::from(*slot)
                .saturating_add(op.delta)
                .clamp(WEIGHT_MIN, WEIGHT_MAX);
            let next = i8::try_from(balanced).unwrap_or(0);
            if next != *slot {
                *slot = next;
                updates = updates.saturating_add(1);
            }
        }
        spikes = spikes.saturating_add(1);
    }
    BrainTrainReport {
        backend: "cpu-reference".to_owned(),
        updates,
        spikes,
        ops: ops.len(),
    }
}

pub fn train_brain(model: &mut BrainModel, ops: &[BrainOp]) -> BrainTrainReport {
    let report = if model.shape.neurons >= 256
        && let Ok(report) = crate::gpu_brain_store::train_gpu(model, ops)
    {
        report
    } else {
        train_cpu(model, ops)
    };
    let n = model.shape.neurons.max(1);
    let mut grouped: Vec<(usize, Vec<usize>)> = Vec::new();
    for op in ops {
        if op.delta == 0 || op.layer >= model.shape.layers {
            continue;
        }
        let row = op.index / n;
        if row >= n {
            continue;
        }
        if let Some(slot) = grouped.iter_mut().find(|item| item.0 == op.layer) {
            slot.1.push(row);
        } else {
            grouped.push((op.layer, vec![row]));
        }
    }
    let mut full: Vec<usize> = Vec::new();
    let mut rows_only: Vec<(usize, Vec<usize>)> = Vec::new();
    for (layer, mut rows) in grouped {
        rows.sort_unstable();
        rows.dedup();
        if rows.len().saturating_mul(8) >= n {
            full.push(layer);
        } else {
            rows_only.push((layer, rows));
        }
    }
    if !full.is_empty() {
        crate::gpu_resident::invalidate_token_logits(&full);
    }
    crate::gpu_resident::invalidate_token_logits_rows(&rows_only);
    report
}

pub fn collect_token_reward_ops(
    model: &BrainModel,
    context_tokens: &[u32],
    chosen_tokens: &[u32],
    rewards_milli: &[i32],
    ops: &mut Vec<BrainOp>,
) {
    let n = model.shape.neurons;
    if n == 0 || chosen_tokens.is_empty() {
        return;
    }
    let last = model.shape.layers.saturating_sub(1);
    for (position, &token) in chosen_tokens.iter().enumerate() {
        let reward = rewards_milli.get(position).copied().unwrap_or(0);
        if reward == 0 {
            continue;
        }
        let magnitude = (reward.abs() / 100).clamp(1, 8);
        let delta = if reward > 0 { magnitude } else { -magnitude };
        let post = crate::u32_to_usize(token) % n;
        let pre_token = context_tokens
            .get(
                context_tokens
                    .len()
                    .saturating_sub(1)
                    .saturating_sub(position % 4),
            )
            .copied()
            .unwrap_or_else(|| context_tokens.first().copied().unwrap_or(token));
        let pre = (crate::u32_to_usize(pre_token).wrapping_add(position)) % n;
        let index = pre.saturating_mul(n).saturating_add(post);
        ops.push(BrainOp {
            layer: last,
            index,
            delta,
        });
    }
}

pub fn apply_token_rewards(
    model: &mut BrainModel,
    context_tokens: &[u32],
    chosen_tokens: &[u32],
    rewards_milli: &[i32],
) -> usize {
    let mut ops = Vec::with_capacity(chosen_tokens.len());
    collect_token_reward_ops(
        model,
        context_tokens,
        chosen_tokens,
        rewards_milli,
        &mut ops,
    );
    if ops.is_empty() {
        return 0;
    }
    train_brain(model, &ops).updates
}

#[cfg(test)]
mod tests {
    use super::{BrainOp, train_brain};
    use crate::brain_model::{BrainModel, BrainShape};

    #[test]
    fn updates_layered_brain_weights() {
        let shape = BrainShape::new(8, 2).expect("shape");
        let mut model = BrainModel::new(shape).expect("model");
        let before = model.weights.clone();
        let ops = vec![
            BrainOp {
                layer: 0,
                index: 0,
                delta: 5,
            },
            BrainOp {
                layer: 1,
                index: 63,
                delta: -3,
            },
        ];
        let report = train_brain(&mut model, &ops);
        assert_eq!(report.updates, 2);
        assert_eq!(report.spikes, 2);
        assert_ne!(before, model.weights);
    }

    #[test]
    fn updates_only_active_layer_when_gpu_available() {
        let shape = BrainShape::new(256, 2).expect("shape");
        let mut model = BrainModel::new(shape).expect("model");
        let layer0 = model.layer(0).to_vec();
        let ops = vec![BrainOp {
            layer: 1,
            index: 7,
            delta: 3,
        }];
        let report = train_brain(&mut model, &ops);
        if crate::gpu_snn::GpuSnn::new().is_ok() {
            assert_eq!(report.backend, "gpu-wgpu", "{report:?}");
        }
        assert_eq!(report.updates, 1, "{report:?}");
        assert_eq!(model.layer(0), layer0.as_slice());
        let repeated = train_brain(&mut model, &ops);
        if crate::gpu_snn::GpuSnn::new().is_ok() {
            assert_eq!(repeated.backend, "gpu-wgpu", "{repeated:?}");
        }
        assert_eq!(repeated.updates, 1, "{repeated:?}");
        assert_eq!(model.layer(0), layer0.as_slice());
    }
}
