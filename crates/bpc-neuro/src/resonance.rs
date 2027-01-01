use crate::geodesic::{GeodesicStep, ThoughtPhase};
use crate::mind_systems::parliament::Faction;
use crate::social_note::SocialNote;
use crate::somatic::ImpulseKind;
use crate::speech_policy::SpeechPolicy;

pub const RESONANCE_THRESHOLD_MILLI: i32 = 720;
pub const RESONANCE_EXTERNAL_BOOST_MILLI: i32 = 550;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ResonanceReport {
    pub coherence_milli: i32,
    pub synchronized: bool,
    pub impulse: Option<ImpulseKind>,
    pub contributors: u8,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ExternalResonance {
    pub resonance_milli: i32,
    pub synchrony_milli: i32,
}

fn f32_from_u32(value: u32) -> f32 {
    value.to_string().parse::<f32>().unwrap_or(0.0)
}

fn f32_to_i32(value: f32) -> i32 {
    let clean = if value.is_finite() { value } else { 0.0 };
    format!("{:.0}", clean.clamp(-1_000_000.0, 1_000_000.0))
        .parse::<i32>()
        .unwrap_or(0)
}

fn phase_from_seed(seed: u64) -> f32 {
    let reduced = u32::try_from(seed % 6283).unwrap_or(0);
    f32_from_u32(reduced) / 1000.0
}

fn impulse_index(impulse: ImpulseKind) -> u32 {
    match impulse {
        ImpulseKind::DirectTruth => 1,
        ImpulseKind::GentleSupport => 2,
        ImpulseKind::GentleRedirect => 3,
        ImpulseKind::FocusedFix => 4,
        ImpulseKind::Celebrate => 5,
    }
}

fn parliament_impulse(faction: Faction) -> ImpulseKind {
    match faction {
        Faction::Researcher => ImpulseKind::FocusedFix,
        Faction::Guardian => ImpulseKind::GentleRedirect,
        Faction::Social => ImpulseKind::GentleSupport,
    }
}

fn phase_impulse(step: &GeodesicStep) -> ImpulseKind {
    match step.phase {
        ThoughtPhase::Ordered => ImpulseKind::DirectTruth,
        ThoughtPhase::Searching => ImpulseKind::FocusedFix,
        ThoughtPhase::Folding | ThoughtPhase::Melted | ThoughtPhase::Dormant => {
            ImpulseKind::GentleSupport
        }
    }
}

fn social_impulse(note: SocialNote, bonding: f32) -> Option<ImpulseKind> {
    if note == SocialNote::DeepBondingOpenness || note == SocialNote::VulnerableTears {
        return Some(ImpulseKind::GentleSupport);
    }
    if note == SocialNote::DirectConfrontation || note == SocialNote::PatternBreak {
        return Some(ImpulseKind::DirectTruth);
    }
    if bonding > 0.72 && matches!(note, SocialNote::None | SocialNote::EmpathyForgiveness) {
        Some(ImpulseKind::GentleSupport)
    } else {
        None
    }
}

fn coherence(phases: &[f32]) -> f32 {
    if phases.is_empty() {
        return 0.0;
    }
    let mut sum_sin = 0.0_f32;
    let mut sum_cos = 0.0_f32;
    for phase in phases {
        sum_sin += phase.sin();
        sum_cos += phase.cos();
    }
    let count = f32_from_u32(u32::try_from(phases.len().min(64)).unwrap_or(1));
    let magnitude = sum_sin.hypot(sum_cos);
    (magnitude / count.max(1.0)).clamp(0.0, 1.0)
}

fn winner_impulse(votes: &[(ImpulseKind, u32)]) -> Option<ImpulseKind> {
    if votes.is_empty() {
        return None;
    }
    let mut best = votes[0].0;
    let mut best_weight = 0_u32;
    let mut runner_up = 0_u32;
    for (impulse, weight) in votes {
        if *weight > best_weight {
            runner_up = best_weight;
            best_weight = *weight;
            best = *impulse;
        } else if *weight > runner_up && *impulse != best {
            runner_up = *weight;
        }
    }
    if best_weight > runner_up {
        Some(best)
    } else {
        None
    }
}

pub fn bind(
    memory_seed: u64,
    somatic: Option<ImpulseKind>,
    parliament: Faction,
    geodesic: Option<&GeodesicStep>,
    note: SocialNote,
    bonding: f32,
    external: ExternalResonance,
) -> ResonanceReport {
    let mut phases = vec![phase_from_seed(memory_seed)];
    let mut votes: Vec<(ImpulseKind, u32)> = Vec::new();
    let mut contributors = 1_u8;
    if let Some(impulse) = somatic {
        phases.push(phase_from_seed(
            0x51f2_7a19_u64.wrapping_add(u64::from(impulse_index(impulse)) * 997),
        ));
        votes.push((impulse, 3));
        contributors = contributors.saturating_add(1);
    }
    let parl_impulse = parliament_impulse(parliament);
    phases.push(phase_from_seed(
        0x9e37_79b9_u64.wrapping_add(u64::from(impulse_index(parl_impulse)) * 313),
    ));
    votes.push((parl_impulse, 2));
    contributors = contributors.saturating_add(1);
    if let Some(step) = geodesic {
        let impulse = phase_impulse(step);
        phases.push(phase_from_seed(step.isomer_tag ^ 0x1234_5678_u64));
        votes.push((impulse, 1));
        contributors = contributors.saturating_add(1);
    }
    if let Some(impulse) = social_impulse(note, bonding) {
        votes.push((impulse, 1));
        contributors = contributors.saturating_add(1);
    }
    let phase_strength =
        f32_from_u32(u32::try_from(external.synchrony_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0;
    let external_boost =
        f32_from_u32(u32::try_from(external.resonance_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0;
    let base = coherence(&phases);
    let blend = external_boost
        .mul_add(0.25, phase_strength * 0.35)
        .clamp(0.0, 0.6);
    let combined = base.mul_add(0.45, 0.35) + blend;
    let coherence_milli = f32_to_i32(combined.clamp(0.0, 1.0) * 1000.0);
    let synchronized = coherence_milli >= RESONANCE_THRESHOLD_MILLI
        || external.resonance_milli >= RESONANCE_EXTERNAL_BOOST_MILLI;
    let impulse = if synchronized {
        winner_impulse(&votes)
    } else {
        None
    };
    ResonanceReport {
        coherence_milli,
        synchronized,
        impulse,
        contributors,
    }
}

pub fn apply_to_policy(policy: &mut SpeechPolicy, report: ResonanceReport) {
    if report.synchronized {
        if let Some(impulse) = report.impulse {
            policy.impulse = impulse;
        }
        policy.directive.push_str(
            " Контуры памяти, тела и парламента вошли в фазовый резонанс: говори из этого единого связного импульса, не дробя его на части.",
        );
    }
}

#[cfg(test)]
#[path = "resonance_tests.rs"]
mod tests;
