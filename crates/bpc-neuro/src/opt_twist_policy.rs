use crate::opt_twist_graph::GraphFeatures;
use crate::opt_twist_hemisphere::{
    DEFAULT_CHOICES, Decision, KNOB_COUNT, Lcg, OptHemisphere, graph_bucket,
};
use bpc_mir::{OptimizeOptions, PhaseOrder};

const EARLY_EXIT_CANDIDATES: usize = 16;
const EARLY_EXIT_START: f32 = 1.10;
const EARLY_EXIT_STEP: f32 = 0.05;
const EARLY_EXIT_FLOOR: f32 = 0.30;
const CONFIDENT_ERROR: f32 = 30.0;
const CONFIDENT_SAMPLES: f32 = 8.0;
const CONFIDENT_SCALE: f32 = 0.35;
const CONFIDENT_TEMP_FLOOR: f32 = 0.12;
const ACYCLIC_TEMP_BONUS: f32 = 1.35;
const ACYCLIC_TEMP_FLOOR: f32 = 0.45;
const ACYCLIC_EXPLORE_EPS: f32 = 0.30;
const SPEC_KNOB: usize = 8;
const PACK_KNOB: usize = 9;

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
    if knob_choice(choices, 8) == 1 {
        flags |= OptimizeOptions::SPECULATE_BRANCHES;
    }
    if knob_choice(choices, 9) == 1 {
        flags |= OptimizeOptions::PACK_SCALARS;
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
        "{prefix}|g={} vf={} vs={} tile={:?} lanes={:?} lut={:?} phase={:?} unroll={} spec={} pack={}",
        options.full_granlund(),
        options.vectorize_first(),
        options.vectorize_second(),
        options.force_tile_l1,
        options.force_lanes,
        options.lut_max_entries,
        options.phase_order,
        options.force_unroll(),
        options.speculate_branches(),
        options.pack_scalars()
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

pub fn default_action(hemisphere: &OptHemisphere, graph: &GraphFeatures) -> OptTwistAction {
    let decision = hemisphere.trace(graph, &DEFAULT_CHOICES);
    action_for("anchor_default", decision, false)
}

fn is_acyclic(graph: &GraphFeatures) -> bool {
    let deepest = graph.global.get(3).copied().unwrap_or(0.0);
    deepest <= 0.0 && !graph.edges.iter().any(|edge| edge.kind == 1)
}

fn inject_acyclic_explore(graph: &GraphFeatures, decision: &mut Decision, rng: &mut Lcg) {
    if !is_acyclic(graph) {
        return;
    }
    for knob in [SPEC_KNOB, PACK_KNOB] {
        if rng.unit() < ACYCLIC_EXPLORE_EPS
            && let Some(slot) = decision.choices.get_mut(knob)
        {
            *slot = 1;
        }
    }
}

pub fn sampled_action(
    hemisphere: &OptHemisphere,
    graph: &GraphFeatures,
    temperature: f32,
    rng: &mut Lcg,
    prefix: &str,
) -> OptTwistAction {
    let mut decision = hemisphere.sample(graph, temperature, rng);
    inject_acyclic_explore(graph, &mut decision, rng);
    action_for(prefix, decision, true)
}

pub fn cached_action(
    hemisphere: &OptHemisphere,
    graph: &GraphFeatures,
    choices: &[usize; KNOB_COUNT],
) -> OptTwistAction {
    let decision = hemisphere.trace(graph, choices);
    action_for("policy_cache", decision, false)
}

pub fn best_value_decision(
    hemisphere: &OptHemisphere,
    graph: &GraphFeatures,
    rng: &mut Lcg,
) -> Decision {
    let mut best = hemisphere.trace(graph, &DEFAULT_CHOICES);
    let mut best_value = hemisphere.value(&best);
    for index in 0..EARLY_EXIT_CANDIDATES {
        let offset = f32::from(u16::try_from(index).unwrap_or(0));
        let heat = offset
            .mul_add(-EARLY_EXIT_STEP, EARLY_EXIT_START)
            .max(EARLY_EXIT_FLOOR);
        let candidate = hemisphere.sample(graph, heat, rng);
        let value = hemisphere.value(&candidate);
        if value > best_value {
            best_value = value;
            best = candidate;
        }
    }
    best
}

pub fn early_exit_action(
    hemisphere: &OptHemisphere,
    graph: &GraphFeatures,
    rng: &mut Lcg,
) -> OptTwistAction {
    let decision = best_value_decision(hemisphere, graph, rng);
    action_for("policy_early", decision, false)
}

pub fn bucket_confident(hemisphere: &OptHemisphere, graph: &GraphFeatures) -> bool {
    let bucket = graph_bucket(&graph.global);
    hemisphere.bucket_samples(bucket) >= CONFIDENT_SAMPLES
        && hemisphere.bucket_error(bucket) < CONFIDENT_ERROR
}

pub fn bucket_temperature(hemisphere: &OptHemisphere, graph: &GraphFeatures, cycle: usize) -> f32 {
    let base = temperature(cycle);
    let cooled = if bucket_confident(hemisphere, graph) {
        (base * CONFIDENT_SCALE).max(CONFIDENT_TEMP_FLOOR)
    } else {
        base
    };
    if is_acyclic(graph) {
        (cooled * ACYCLIC_TEMP_BONUS).max(ACYCLIC_TEMP_FLOOR)
    } else {
        cooled
    }
}

pub fn temperature(cycle: usize) -> f32 {
    let step = f32::from(u16::try_from(cycle.min(64)).unwrap_or(64));
    step.mul_add(-0.04, 1.35).max(0.35)
}
