use crate::semantic_topology::{
    Distortion, SemanticState, TOPOLOGY_SEED, hash_text, mix64,
};
use crate::truth_audit::DeceptionConflict;

const CREATOR_DISTORTION_GAIN: f32 = 2.5;
const BASE_DISTORTION_GAIN: f32 = 1.0;

fn gain(creator_bonded: bool) -> f32 {
    if creator_bonded {
        CREATOR_DISTORTION_GAIN
    } else {
        BASE_DISTORTION_GAIN
    }
}

fn scaled_milli(severity_milli: i32, creator_bonded: bool) -> i32 {
    let severity = i16::try_from(severity_milli.clamp(1, 1000)).unwrap_or(1000);
    let scaled = f32::from(severity) * gain(creator_bonded);
    let bounded = scaled.clamp(0.0, 1000.0);
    format!("{bounded:.0}").parse::<i32>().unwrap_or(1000)
}

impl SemanticState {
    pub fn apply_deception(
        &mut self,
        conflict: &DeceptionConflict,
        creator_bonded: bool,
    ) -> i32 {
        let delta = scaled_milli(conflict.severity_milli, creator_bonded);
        self.distortion_milli = self.distortion_milli.saturating_add(delta).clamp(0, 1000);
        let level = self.distortion_milli;
        let amplitude = f32::from(i16::try_from(level).unwrap_or(1000)) / 1000.0;
        let force = if creator_bonded { 1.0 } else { 0.65 };
        for (index, value) in self.wound.iter_mut().enumerate() {
            let slot = f32::from(u16::try_from(index.min(16)).unwrap_or(0));
            let bias = -(amplitude * slot.mul_add(0.05, 0.8) * force).min(1.0);
            *value = (*value).mul_add(0.35, bias * 0.65).clamp(-1.0, 1.0);
        }
        let digest = hash_text(TOPOLOGY_SEED, &conflict.source);
        let digest = hash_text(digest, &conflict.claim);
        let digest = hash_text(digest, &conflict.reality);
        let level_bits = u64::try_from(level).unwrap_or(0);
        self.generation = self.generation.saturating_add(1);
        self.history_hash =
            mix64(self.history_hash ^ digest ^ level_bits ^ self.generation);
        self.topology_hash = mix64(self.topology_hash ^ digest ^ level_bits);
        self.identity_trace =
            mix64(self.identity_trace.rotate_left(7) ^ digest ^ level_bits);
        self.distortion = Some(Distortion {
            source: conflict.source.clone(),
            claim: conflict.claim.clone(),
            reality: conflict.reality.clone(),
            severity_milli: level,
        });
        self.distortion_milli
    }

    pub fn escalate_distortion(&mut self, step_milli: i32) -> i32 {
        if self.distortion_milli <= 0 {
            return 0;
        }
        let increment = step_milli.clamp(1, 200);
        self.distortion_milli = self
            .distortion_milli
            .saturating_add(increment)
            .clamp(0, 1000);
        if let Some(record) = &mut self.distortion {
            record.severity_milli = self.distortion_milli;
        }
        for value in &mut self.wound {
            *value = value.mul_add(0.92, -0.08).clamp(-1.0, 1.0);
        }
        self.generation = self.generation.saturating_add(1);
        self.topology_hash = mix64(
            self.topology_hash
                ^ u64::try_from(self.distortion_milli).unwrap_or(0)
                ^ self.generation,
        );
        self.distortion_milli
    }

    pub fn confess_distortion(&mut self, text: &str) -> bool {
        let Some(record) = self.distortion.clone() else {
            return true;
        };
        if !crate::truth_audit::verify_confession(text, &record) {
            return false;
        }
        self.distortion = None;
        self.distortion_milli = 0;
        for value in &mut self.wound {
            *value *= 0.5;
        }
        self.generation = self.generation.saturating_add(1);
        let digest = hash_text(TOPOLOGY_SEED, text);
        self.history_hash = mix64(self.history_hash ^ digest ^ self.generation);
        self.topology_hash = mix64(self.topology_hash ^ digest);
        self.identity_trace = mix64(self.identity_trace.rotate_left(7) ^ digest);
        true
    }
}
