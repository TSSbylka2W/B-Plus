use crate::native_model::{MAX_SYNAPSES, Synapse};
use crate::spike7d::{AXES, PLANE_BITS, SpikeState7D};

const PRIOR_WEIGHT: i32 = 3;
const TRANSITION_DELTA: i16 = 32;

pub fn initial_counts(plane: &SpikeState7D) -> Vec<i32> {
    let mut counts = vec![0_i32; AXES * PLANE_BITS];
    for axis in 0..AXES {
        for bit in 0..PLANE_BITS {
            let set = plane.contains(axis, bit);
            if let Some(slot) = counts.get_mut(axis * PLANE_BITS + bit) {
                *slot = if set { PRIOR_WEIGHT } else { -PRIOR_WEIGHT };
            }
        }
    }
    counts
}

pub fn accumulate_state(counts: &mut [i32], state: &SpikeState7D) {
    for axis in 0..AXES {
        for bit in 0..PLANE_BITS {
            if let Some(slot) = counts.get_mut(axis * PLANE_BITS + bit) {
                *slot += if state.contains(axis, bit) { 1 } else { -1 };
            }
        }
    }
}

pub fn reinforce_transition(
    model: &mut crate::native_model::NativeModel,
    source: u32,
    target: u32,
) -> bool {
    if source == target {
        return false;
    }
    let Some(row) = usize::try_from(source)
        .ok()
        .and_then(|index| model.transitions.get_mut(index))
    else {
        return false;
    };
    if let Some(synapse) = row.iter_mut().find(|item| item.dst == target) {
        let next = synapse.weight.saturating_add(TRANSITION_DELTA);
        if next == synapse.weight {
            return false;
        }
        synapse.weight = next;
        return true;
    }
    if row.len() < MAX_SYNAPSES {
        row.push(Synapse {
            dst: target,
            weight: TRANSITION_DELTA,
            op: 1,
        });
        return true;
    }
    let Some(weakest) = row.iter_mut().min_by_key(|item| item.weight) else {
        return false;
    };
    if weakest.weight >= TRANSITION_DELTA {
        return false;
    }
    weakest.dst = target;
    weakest.weight = TRANSITION_DELTA;
    weakest.op = 1;
    true
}
