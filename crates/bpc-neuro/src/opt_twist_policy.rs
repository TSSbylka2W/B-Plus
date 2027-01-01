use crate::opt_twist_hemisphere::{
    DEFAULT_CHOICES, Decision, KNOB_COUNT, Lcg, OptHemisphere,
};
use bpc_mir::{OptimizeOptions, PhaseOrder};

const TILES: [Option<usize>; 5] = [None, Some(0), Some(16), Some(32), Some(64)];
const LANES: [Option<usize>; 5] = [None, Some(1), Some(4), Some(8), Some(16)];
const LUTS: [Option<usize>; 6] = [None, Some(0), Some(8), Some(16), Some(32), Some(64)];
const PHASES: [PhaseOrder; 4] = [
    PhaseOrder::Default,
    PhaseOrder::BitPackFirst,
    PhaseOrder::PolyhedralFirst,
    PhaseOrder::LutFirst,
];

pub struct OptTwistAction {
    pub name: String,
    pub options: OptimizeOptions,
    pub decision: Decision,
    pub sampled: bool,
}

fn knob_choice(choices: &[usize; KNOB_COUNT], knob: usize) -> usize {
    choices.get(knob).copied().unwrap_or(0)
}

pub fn options_for(choices: &[usize; KNOB_COUNT]) -> OptimizeOptions {
    let mut flags = 0_u8;
    if knob_choice(choices, 0) == 1 {
        flags |= OptimizeOptions::FULL_GRANLUND;
    }
    if knob_choice(choices, 1) == 1 {
        flags |= OptimizeOptions::VECTORIZE_FIRST;
    }
    if knob_choice(choices, 2) == 1 {
        flags |= OptimizeOptions::VECTORIZE_SECOND;
    }
    if knob_choice(choices, 7) == 1 {
        flags |= OptimizeOptions::FORCE_UNROLL;
    }
    OptimizeOptions {
        flags,
        force_tile_l1: TILES.get(knob_choice(choices, 3)).copied().flatten(),
        force_lanes: LANES.get(knob_choice(choices, 4)).copied().flatten(),
        lut_max_entries: LUTS.get(knob_choice(choices, 5)).copied().flatten(),
        phase_order: PHASES
            .get(knob_choice(choices, 6))
            .copied()
            .unwrap_or(PhaseOrder::Default),
    }
}

fn label(prefix: &str, options: OptimizeOptions) -> String {
    format!(
        "{prefix}|g={} vf={} vs={} tile={:?} lanes={:?} lut={:?} phase={:?} unroll={}",
        options.full_granlund(),
        options.vectorize_first(),
        options.vectorize_second(),
        options.force_tile_l1,
        options.force_lanes,
        options.lut_max_entries,
        options.phase_order,
        options.force_unroll()
    )
}

fn action_for(prefix: &str, decision: Decision, sampled: bool) -> OptTwistAction {
    let options = options_for(&decision.choices);
    let name = label(prefix, options);
    OptTwistAction {
        name,
        options,
        decision,
        sampled,
    }
}

pub fn default_action(hemisphere: &OptHemisphere, features: &[f32]) -> OptTwistAction {
    let decision = hemisphere.trace(features, &DEFAULT_CHOICES);
    action_for("anchor_default", decision, false)
}

pub fn sampled_action(
    hemisphere: &OptHemisphere,
    features: &[f32],
    temperature: f32,
    rng: &mut Lcg,
    prefix: &str,
) -> OptTwistAction {
    let decision = hemisphere.sample(features, temperature, rng);
    action_for(prefix, decision, true)
}

pub fn temperature(cycle: usize) -> f32 {
    let step = f32::from(u16::try_from(cycle.min(64)).unwrap_or(64));
    step.mul_add(-0.04, 1.35).max(0.35)
}
