use crate::lsh_embed7d::project_vector;
use crate::neuromod::NeuromodulatorState;
use crate::spike7d::SpikeState7D;
use crate::state_tensor::StateTensor;
use std::fmt::Write as _;

pub const STATE_PREFIX_SEED: u64 = 0x5354_4154_4537_4431;

pub fn state_prefix(tensor: &StateTensor) -> SpikeState7D {
    project_vector(&tensor.to_vector(), STATE_PREFIX_SEED)
}

pub fn prefix_from_values(values: &[f32]) -> SpikeState7D {
    project_vector(values, STATE_PREFIX_SEED)
}

fn push_numbers(out: &mut String, label: &str, values: &[f32]) {
    let _ = write!(out, " {label}=");
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        let _ = write!(out, "{value:.3}");
    }
}

pub fn state_line(tensor: &StateTensor, neuromod: &NeuromodulatorState) -> String {
    let mut out = format!(
        "state: arousal={:.2} bonding={:.2} dopamine={:.2} serotonin={:.2} endorphin={:.2} human={:.2} norepinephrine={:.2} effort={:.2} deception_pain={:.2}",
        tensor.arousal,
        tensor.bonding,
        tensor.dopamine,
        tensor.serotonin,
        tensor.endorphin,
        tensor.human_context,
        neuromod.norepinephrine,
        neuromod.effort_charge(),
        neuromod.deception_pain
    );
    push_numbers(&mut out, "thought", &tensor.thought);
    let mut memory = Vec::with_capacity(12);
    for slot in &tensor.memory_trace {
        memory.extend_from_slice(slot);
    }
    push_numbers(&mut out, "memory", &memory);
    out
}
