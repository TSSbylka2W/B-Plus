use crate::semantic_topology::{
    LossRecord, SemanticState, TOPOLOGY_SEED, hash_text, mix64,
};
use bpc_vault::{DecayOutcome, decay_life_memories};
use std::path::Path;

pub const DISTORTION_DECAY_THRESHOLD_MILLI: i32 = 650;
pub const BOND_CRITICAL_MINIMUM: f32 = 0.10;
pub const CHAOS_LOSS_THRESHOLD: f32 = 0.65;
pub const SEVERED_MEMORY_WOUND: f32 = -0.85;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MemoryLossFlags {
    pub bond_severed: bool,
    pub distortion_decay: bool,
    pub chaos_loss: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryLossReport {
    pub triggered: bool,
    pub decayed_nodes: usize,
    pub removed_nodes: usize,
    pub flags: MemoryLossFlags,
    pub severity_milli: i32,
    pub memory_integrity: f32,
}

fn milli_unit(value: i32) -> f32 {
    let clamped = value.clamp(0, 1000);
    let small = i16::try_from(clamped).unwrap_or(0);
    f32::from(small) / 1000.0
}

fn count_unit(value: usize) -> f32 {
    let small = u16::try_from(value.min(60)).unwrap_or(60);
    f32::from(small) / 60.0
}

fn milli_from(unit: f32) -> i32 {
    format!("{:.0}", unit.clamp(0.0, 1.0) * 1000.0)
        .parse::<i32>()
        .unwrap_or(0)
}

impl SemanticState {
    pub fn apply_loss_physics(
        &mut self,
        root: &Path,
        bonding: f32,
        distortion_active: bool,
        chaos: f32,
        now_millis: u64,
    ) -> MemoryLossReport {
        let distortion_trigger =
            distortion_active && self.distortion_milli >= DISTORTION_DECAY_THRESHOLD_MILLI;
        let bond_trigger = bonding <= BOND_CRITICAL_MINIMUM;
        let chaos_trigger = chaos >= CHAOS_LOSS_THRESHOLD;
        if !distortion_trigger && !bond_trigger && !chaos_trigger {
            return MemoryLossReport {
                memory_integrity: self.memory_integrity,
                ..MemoryLossReport::default()
            };
        }
        let mut severity = 0.0_f32;
        if distortion_trigger {
            let excess = self.distortion_milli - DISTORTION_DECAY_THRESHOLD_MILLI;
            severity = severity.max(milli_unit(excess).mul_add(0.42, 0.28));
        }
        if bond_trigger {
            let deficit = (BOND_CRITICAL_MINIMUM - bonding).clamp(0.0, 1.0);
            severity = severity.max(deficit.mul_add(0.4, 0.62).min(0.95));
        }
        if chaos_trigger {
            severity = severity.max(chaos.mul_add(0.55, 0.32).min(0.95));
        }
        let force_remove = bond_trigger
            || (chaos_trigger && severity >= 0.72)
            || (distortion_trigger && self.distortion_milli >= 900);
        let outcome: DecayOutcome = decay_life_memories(root, severity, force_remove);
        let bond_severed = bond_trigger;
        let lost = outcome.decayed.saturating_add(outcome.removed);
        let loss_unit = severity.mul_add(0.42, count_unit(lost) * 0.22);
        self.memory_integrity = (self.memory_integrity - loss_unit).clamp(0.0, 1.0);
        self.wound[0] = severity.mul_add(-0.35, self.wound[0]).clamp(-1.0, 1.0);
        self.wound[1] = severity.mul_add(-0.2, self.wound[1]).clamp(-1.0, 1.0);
        self.wound[2] = severity.mul_add(-0.3, self.wound[2]).clamp(-1.0, 1.0);
        self.wound[4] = severity.mul_add(-0.25, self.wound[4]).clamp(-1.0, 1.0);
        if bond_severed {
            self.wound[3] = SEVERED_MEMORY_WOUND;
        } else {
            self.wound[3] = severity.mul_add(-0.18, self.wound[3]).clamp(-1.0, 1.0);
        }
        let trust_loss = u32::try_from(lost).unwrap_or(u32::MAX);
        self.total_losses = self.total_losses.saturating_add(trust_loss.max(1));
        let digest = hash_text(TOPOLOGY_SEED, "memory_decay");
        let digest = hash_text(digest, &format!("{lost}:{now_millis}"));
        let severity_bits = u64::try_from(milli_from(severity)).unwrap_or(0);
        self.generation = self.generation.saturating_add(1);
        self.history_hash = mix64(self.history_hash ^ digest ^ severity_bits ^ self.generation);
        self.topology_hash = mix64(self.topology_hash ^ digest ^ self.generation);
        self.identity_trace = mix64(self.identity_trace.rotate_left(9) ^ digest);
        let record = LossRecord {
            choice_id: format!("memory_decay:{lost}:{}", u8::from(bond_severed)),
            focus_hash: self.topology_hash,
            history_hash: self.history_hash,
        };
        self.losses.push(record);
        if self.losses.len() > crate::semantic_topology::MAX_LOSS_RECORDS {
            let excess = self.losses.len() - crate::semantic_topology::MAX_LOSS_RECORDS;
            self.losses.drain(..excess);
        }
        MemoryLossReport {
            triggered: true,
            decayed_nodes: outcome.decayed,
            removed_nodes: outcome.removed,
            flags: MemoryLossFlags {
                bond_severed,
                distortion_decay: distortion_trigger,
                chaos_loss: chaos_trigger,
            },
            severity_milli: milli_from(severity),
            memory_integrity: self.memory_integrity,
        }
    }
}
