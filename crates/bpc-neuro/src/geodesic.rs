use crate::dmn::resonance;
use crate::neuromod::NeuromodulatorState;
use crate::state_tensor::{MEMORY_SLOTS, StateTensor, THOUGHT_DIM};

pub const GEODESIC_DIM: usize = 5;
pub const ORDERED_THRESHOLD: f32 = 0.70;
pub const FOLDING_THRESHOLD: f32 = 0.55;
pub const SEARCHING_THRESHOLD: f32 = 0.35;
pub const MAX_TRAJECTORY: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GeodesicPoint {
    pub activation: f32,
    pub flow: f32,
    pub entropy_suppression: f32,
    pub reflection: f32,
    pub exploration: f32,
}

impl GeodesicPoint {
    pub fn as_array(self) -> [f32; GEODESIC_DIM] {
        [
            self.activation,
            self.flow,
            self.entropy_suppression,
            self.reflection,
            self.exploration,
        ]
    }

    pub fn mean(self) -> f32 {
        self.as_array().iter().sum::<f32>() / 5.0
    }

    pub fn synchronization(self) -> f32 {
        let mean = self.mean();
        let variance = self
            .as_array()
            .iter()
            .map(|value| (*value - mean).powi(2))
            .sum::<f32>()
            / 5.0;
        (mean * variance.sqrt().mul_add(-0.5, 1.0)).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ThoughtPhase {
    Ordered,
    Folding,
    Searching,
    Melted,
    Dormant,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SemanticBond {
    pub strong: f32,
    pub reflective: f32,
    pub weak: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GeodesicStep {
    pub point: GeodesicPoint,
    pub energy: f32,
    pub synchronization: f32,
    pub action: f32,
    pub phase: ThoughtPhase,
    pub bond: SemanticBond,
    pub unresolved: f32,
    pub isomer_tag: u64,
}

fn thought_rms(thought: &[f32; THOUGHT_DIM]) -> f32 {
    let mut sum = 0.0_f32;
    for value in thought {
        sum = value.mul_add(*value, sum);
    }
    (sum / 8.0).sqrt().clamp(0.0, 1.0)
}

fn thought_spread(thought: &[f32; THOUGHT_DIM]) -> f32 {
    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    for value in thought {
        low = low.min(*value);
        high = high.max(*value);
    }
    if low.is_finite() && high.is_finite() {
        (high - low).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn cosine(left: &[f32; THOUGHT_DIM], right: &[f32; THOUGHT_DIM]) -> f32 {
    let mut dot = 0.0_f32;
    let mut left_norm = 0.0_f32;
    let mut right_norm = 0.0_f32;
    for (a, b) in left.iter().zip(right.iter()) {
        dot = a.mul_add(*b, dot);
        left_norm = a.mul_add(*a, left_norm);
        right_norm = b.mul_add(*b, right_norm);
    }
    if left_norm <= 1.0e-6 || right_norm <= 1.0e-6 {
        return 0.0;
    }
    (dot / (left_norm.sqrt() * right_norm.sqrt())).clamp(0.0, 1.0)
}

fn memory_alignment(tensor: &StateTensor) -> f32 {
    let mut best = 0.0_f32;
    for slot in &tensor.memory_trace[..MEMORY_SLOTS] {
        best = best.max(resonance(&tensor.thought, slot));
    }
    best
}

fn point_distance(left: GeodesicPoint, right: GeodesicPoint) -> f32 {
    let mut sum = 0.0_f32;
    for (a, b) in left.as_array().iter().zip(right.as_array().iter()) {
        let diff = a - b;
        sum = diff.mul_add(diff, sum);
    }
    sum.sqrt()
}

pub fn phase_from_sync(sync: f32) -> ThoughtPhase {
    if sync >= ORDERED_THRESHOLD {
        ThoughtPhase::Ordered
    } else if sync >= FOLDING_THRESHOLD {
        ThoughtPhase::Folding
    } else if sync >= SEARCHING_THRESHOLD {
        ThoughtPhase::Searching
    } else {
        ThoughtPhase::Melted
    }
}

fn gap_square(value: f32, weight: f32) -> f32 {
    let gap = 1.0 - value;
    gap.mul_add(gap, 0.0) * weight
}

fn geodesic_energy(point: GeodesicPoint, action: f32) -> f32 {
    let action_term = action * action * 0.5;
    let shortfall = gap_square(point.flow, 0.25)
        + gap_square(point.entropy_suppression, 0.25)
        + gap_square(point.reflection, 0.20)
        + gap_square(point.exploration, 0.15);
    (action_term + shortfall).clamp(0.0, 2.0)
}

fn hash_f32(mut hash: u64, value: f32) -> u64 {
    hash ^= u64::from(value.to_bits());
    hash.wrapping_mul(0x0000_0100_0000_01b3)
}

fn isomer_tag(point: GeodesicPoint, bond: SemanticBond) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for value in point
        .as_array()
        .into_iter()
        .chain([bond.strong, bond.reflective, bond.weak])
    {
        hash = hash_f32(hash, value);
    }
    hash
}

fn step_signature(step: &GeodesicStep) -> [f32; 8] {
    let point = step.point.as_array();
    let bond = step.bond;
    [
        point[0],
        point[1],
        point[2],
        point[3],
        point[4],
        bond.strong,
        bond.reflective,
        bond.weak,
    ]
}

pub fn isomer_distance(left: &GeodesicStep, right: &GeodesicStep) -> f32 {
    if left.isomer_tag == right.isomer_tag {
        return 0.0;
    }
    let mut sum = 0.0_f32;
    for (a, b) in step_signature(left)
        .iter()
        .zip(step_signature(right).iter())
    {
        sum += (a - b).abs();
    }
    (sum / 8.0).clamp(0.0, 1.0)
}

#[derive(Clone, Debug, Default)]
pub struct GeodesicMind {
    previous_thought: Option<[f32; THOUGHT_DIM]>,
    previous_point: Option<GeodesicPoint>,
    steps: u64,
    path: Vec<u64>,
    last_step: Option<GeodesicStep>,
}

impl GeodesicMind {
    pub fn steps(&self) -> u64 {
        self.steps
    }

    pub fn path_len(&self) -> usize {
        self.path.len()
    }

    pub fn last_step(&self) -> Option<&GeodesicStep> {
        self.last_step.as_ref()
    }

    pub fn previous_point(&self) -> Option<GeodesicPoint> {
        self.previous_point
    }

    pub fn last_isomer(&self) -> Option<u64> {
        self.last_step
            .as_ref()
            .map(|step| step.isomer_tag)
            .or_else(|| self.path.last().copied())
    }

    pub fn seed_trajectory(
        &mut self,
        thought: [f32; THOUGHT_DIM],
        point: GeodesicPoint,
        isomer: u64,
    ) {
        self.previous_thought = Some(thought);
        self.previous_point = Some(point);
        if self.path.len() >= MAX_TRAJECTORY {
            self.path.remove(0);
        }
        self.path.push(isomer);
        self.steps = self.steps.saturating_add(1);
    }

    fn build_point(&self, tensor: &StateTensor, neuromod: &NeuromodulatorState) -> GeodesicPoint {
        let rms = thought_rms(&tensor.thought);
        let activation = rms
            .mul_add(0.55, tensor.dopamine.mul_add(0.25, tensor.arousal * 0.20))
            .clamp(0.0, 1.0);
        let flow = self.previous_thought.as_ref().map_or_else(
            || {
                tensor
                    .edit_velocity
                    .mul_add(0.5, tensor.human_context * 0.5)
                    .clamp(0.0, 1.0)
            },
            |previous| cosine(previous, &tensor.thought),
        );
        let spread = thought_spread(&tensor.thought);
        let entropy_suppression = (1.0 - spread)
            .mul_add(0.7, neuromod.serotonin * 0.3)
            .clamp(0.0, 1.0);
        let alignment = memory_alignment(tensor);
        let reflection = alignment
            .mul_add(0.6, tensor.bonding.mul_add(0.2, tensor.serotonin * 0.2))
            .clamp(0.0, 1.0);
        let exploration = (1.0 - alignment)
            .mul_add(
                0.5,
                tensor
                    .edit_sharpness
                    .mul_add(0.25, tensor.human_context * 0.25),
            )
            .clamp(0.0, 1.0);
        GeodesicPoint {
            activation,
            flow,
            entropy_suppression,
            reflection,
            exploration,
        }
    }

    pub fn observe(
        &mut self,
        tensor: &StateTensor,
        neuromod: &NeuromodulatorState,
    ) -> GeodesicStep {
        let point = self.build_point(tensor, neuromod);
        let sync = point.synchronization();
        let action = self
            .previous_point
            .map_or(0.1, |previous| point_distance(previous, point));
        let energy = geodesic_energy(point, action);
        let phase = phase_from_sync(sync);
        let bond = SemanticBond {
            strong: sync * point.activation,
            reflective: point.reflection * sync.mul_add(0.5, 0.5),
            weak: point.exploration * sync.mul_add(-0.5, 1.0),
        };
        let unresolved = (1.0 - sync) * point.activation.mul_add(0.5, 0.5);
        let tag = isomer_tag(point, bond);
        let step = GeodesicStep {
            point,
            energy,
            synchronization: sync,
            action,
            phase,
            bond,
            unresolved,
            isomer_tag: tag,
        };
        self.previous_thought = Some(tensor.thought);
        self.previous_point = Some(point);
        self.steps = self.steps.saturating_add(1);
        if self.path.len() >= MAX_TRAJECTORY {
            self.path.remove(0);
        }
        self.path.push(tag);
        self.last_step = Some(step.clone());
        step
    }
}
