use crate::admissibility::AdmissibilitySummary;
use crate::geodesic::{GeodesicPoint, GeodesicStep, SemanticBond, phase_from_sync};

pub const MAX_LOSS_RECORDS: usize = 64;
pub(crate) const TOPOLOGY_SEED: u64 = 0xcbf2_9ce4_8422_2325;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LossRecord {
    pub choice_id: String,
    pub focus_hash: u64,
    pub history_hash: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Distortion {
    pub source: String,
    pub claim: String,
    pub reality: String,
    pub severity_milli: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SemanticState {
    pub history_hash: u64,
    pub topology_hash: u64,
    pub identity_trace: u64,
    pub wound: [f32; 5],
    pub losses: Vec<LossRecord>,
    pub total_losses: u32,
    pub generation: u64,
    pub distortion_milli: i32,
    pub distortion: Option<Distortion>,
    pub memory_integrity: f32,
}

impl Default for SemanticState {
    fn default() -> Self {
        Self {
            history_hash: TOPOLOGY_SEED,
            topology_hash: TOPOLOGY_SEED,
            identity_trace: TOPOLOGY_SEED,
            wound: [0.0; 5],
            losses: Vec::new(),
            total_losses: 0,
            generation: 0,
            distortion_milli: 0,
            distortion: None,
            memory_integrity: 1.0,
        }
    }
}

pub(crate) fn hash_text(mut hash: u64, text: &str) -> u64 {
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub(crate) fn mix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn unit_from_bits(bits: u16) -> f32 {
    f32::from(bits) / 32767.5 - 1.0
}

fn wound_delta(id: &str, slot: u32) -> f32 {
    let hash = mix64(hash_text(TOPOLOGY_SEED, id) ^ u64::from(slot));
    let bits = u16::try_from((hash >> 32) & 0xffff).unwrap_or(0);
    unit_from_bits(bits)
}

impl SemanticState {
    pub fn absorb(&mut self, summary: &AdmissibilitySummary, active_isomer: u64) -> usize {
        if summary.refused == 0 && summary.admitted == 0 {
            return 0;
        }
        self.generation = self.generation.saturating_add(1);
        let mut added = 0_usize;
        let targets: Vec<String> = if summary.closed.is_empty() {
            let best = summary.best.as_deref().unwrap_or("none");
            vec![format!("choice:{best}")]
        } else {
            summary.closed.clone()
        };
        for target in targets {
            let focus = mix64(
                self.topology_hash
                    ^ summary.history_hash
                    ^ summary.future_signature
                    ^ self.generation
                    ^ hash_text(TOPOLOGY_SEED, &target),
            );
            let mut wound = self.wound;
            for (slot, value) in wound.iter_mut().enumerate() {
                let index = u32::try_from(slot).unwrap_or(0);
                let delta = wound_delta(&target, index);
                *value = value.mul_add(0.85, delta * 0.15).clamp(-1.0, 1.0);
            }
            self.wound = wound;
            self.topology_hash = mix64(self.topology_hash ^ focus ^ active_isomer);
            self.identity_trace = mix64(self.identity_trace.rotate_left(7) ^ focus);
            self.losses.push(LossRecord {
                choice_id: target,
                focus_hash: focus,
                history_hash: self.history_hash,
            });
            if self.losses.len() > MAX_LOSS_RECORDS {
                let excess = self.losses.len() - MAX_LOSS_RECORDS;
                self.losses.drain(..excess);
            }
            self.total_losses = self.total_losses.saturating_add(1);
            added = added.saturating_add(1);
        }
        self.history_hash = mix64(
            self.history_hash
                ^ summary.history_hash
                ^ summary.future_signature
                ^ self.generation,
        );
        added
    }

    pub fn record_bonding(&mut self, strength: f32) {
        let amount = strength.clamp(0.0, 1.0);
        let bits = u64::from(amount.to_bits());
        self.history_hash = mix64(self.history_hash ^ bits ^ hash_text(TOPOLOGY_SEED, "bond"));
        self.topology_hash = mix64(self.topology_hash ^ self.history_hash);
        self.identity_trace = mix64(self.identity_trace.rotate_left(11) ^ self.topology_hash);
        self.generation = self.generation.saturating_add(1);
    }

    pub fn bias_point(&self, point: GeodesicPoint) -> GeodesicPoint {
        let wound = self.wound;
        GeodesicPoint {
            activation: wound[0].mul_add(0.04, point.activation).clamp(0.0, 1.0),
            flow: wound[1].mul_add(0.03, point.flow).clamp(0.0, 1.0),
            entropy_suppression: wound[2]
                .mul_add(0.04, point.entropy_suppression)
                .clamp(0.0, 1.0),
            reflection: wound[3].mul_add(0.05, point.reflection).clamp(0.0, 1.0),
            exploration: wound[4].mul_add(0.05, point.exploration).clamp(0.0, 1.0),
        }
    }

    pub fn apply_to_step(&self, step: &mut GeodesicStep) {
        let point = self.bias_point(step.point);
        let sync = point.synchronization();
        let strong_base = sync.mul_add(point.activation, 0.0);
        let reflective_base = point.reflection * sync.mul_add(0.5, 0.5);
        let weak_base = point.exploration * sync.mul_add(-0.5, 1.0);
        let bond = SemanticBond {
            strong: self.wound[0].mul_add(0.03, strong_base).clamp(0.0, 1.0),
            reflective: self.wound[3].mul_add(0.04, reflective_base).clamp(0.0, 1.0),
            weak: self.wound[4].mul_add(0.04, weak_base).clamp(0.0, 1.0),
        };
        let unresolved_base = self.wound[1].mul_add(0.05, step.unresolved);
        step.point = point;
        step.synchronization = sync;
        step.bond = bond;
        step.unresolved = self.wound[2].mul_add(0.03, unresolved_base).clamp(0.0, 1.0);
        if self.distortion_milli > 0 {
            apply_distortion_to_step(self.distortion_milli, step);
        }
        step.isomer_tag = mix64(
            step.isomer_tag ^ self.topology_hash ^ self.identity_trace ^ self.generation,
        );
    }
}

fn apply_distortion_to_step(distortion_milli: i32, step: &mut GeodesicStep) {
    let clamped = distortion_milli.clamp(0, 1000);
    let fault = f32::from(i16::try_from(clamped).unwrap_or(1000)) / 1000.0;
    let damping = fault.mul_add(-0.7, 1.0).max(0.0);
    step.point.flow *= damping;
    step.point.entropy_suppression *= damping;
    step.point.reflection *= damping;
    let ceiling = fault.mul_add(-0.25, 0.55).max(0.0);
    let sync = step.point.synchronization().min(ceiling);
    step.synchronization = sync;
    step.phase = phase_from_sync(sync);
    step.unresolved = step.unresolved.max(fault.mul_add(0.40, 0.55)).clamp(0.0, 1.0);
    step.energy = step.energy.max(fault.mul_add(0.5, 1.0)).min(2.0);
}
