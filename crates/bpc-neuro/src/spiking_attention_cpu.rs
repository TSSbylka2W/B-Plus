use crate::gpu_snn_types::AXES;
use crate::spiking_attention::{
    AttentionConfig, AttentionState, KV_DECAY, KV_QUANTUM, decay_value, key_lane, sat_add,
    unpack_event, value_lane,
};
use crate::{NeuroError, Result, usize_to_u32};

pub fn run_cpu_reference(config: &AttentionConfig, events: &[u32]) -> Result<AttentionState> {
    config.validate()?;
    let expected = config.batch.saturating_mul(config.steps);
    if events.len() != expected {
        return Err(NeuroError::Model(
            "attention events length mismatch".to_owned(),
        ));
    }
    let mut state = AttentionState::zero(config.batch, config.dim);
    for batch_index in 0..config.batch {
        let row = batch_index.saturating_mul(config.steps);
        for step in 0..config.steps {
            let Some(&event) = events.get(row + step) else {
                continue;
            };
            let (axis, token) = unpack_event(event);
            let step_u32 = usize_to_u32(step);
            let axis_u32 = usize_to_u32(axis);
            let base = (batch_index * AXES + axis) * config.dim;
            for channel in 0..config.dim {
                let lane = channel >> 5;
                let bit = channel & 31;
                let key = key_lane(token, step_u32, axis_u32, lane);
                if (key >> bit) & 1 == 0 {
                    continue;
                }
                let value = value_lane(token, step_u32, axis_u32, lane);
                let existing = state.kv.get(base + channel).copied().unwrap_or(0);
                let decayed = decay_value(existing, KV_DECAY);
                let value_bit = (value >> bit) & 1;
                let increment = KV_QUANTUM.saturating_mul(value_bit.saturating_add(1));
                if let Some(slot) = state.kv.get_mut(base + channel) {
                    *slot = sat_add(decayed, increment);
                }
            }
            let norm_index = batch_index.saturating_mul(AXES).saturating_add(axis);
            if let Some(slot) = state.norm.get_mut(norm_index) {
                *slot = sat_add(*slot, 1);
            }
        }
    }
    Ok(state)
}
