use std::fmt::Write as _;

use crate::geodesic::ThoughtPhase;
use crate::neuromod::{BONDING_BASELINE, ENDORPHIN_BASELINE, NeuromodulatorState};
use crate::social_note::SocialNote;
use crate::trajectory::TrajectorySnapshot;

pub struct ExtraState {
    pub last_social_note: SocialNote,
    pub identity_guard: bool,
    pub deep_bond_committed: bool,
    pub pending_thought: String,
    pub pending_millis: u64,
    pub last_unresolved: f32,
    pub last_phase: ThoughtPhase,
    pub recent_signatures: Vec<u64>,
    pub irritation_temp: f32,
    pub vulnerability_charge: f32,
    pub guardedness: f32,
    pub genuine_care: f32,
    pub praise_heat: f32,
    pub bonding_base: f32,
    pub endorphin_base: f32,
    pub interruption_streak: u32,
    pub ignore_ticks: u32,
    pub probe_hits: u32,
}

impl Default for ExtraState {
    fn default() -> Self {
        Self {
            last_social_note: SocialNote::None,
            identity_guard: false,
            deep_bond_committed: false,
            pending_thought: String::new(),
            pending_millis: 0,
            last_unresolved: 0.0,
            last_phase: ThoughtPhase::Ordered,
            recent_signatures: Vec::new(),
            irritation_temp: 0.0,
            vulnerability_charge: 0.0,
            guardedness: 0.35,
            genuine_care: 0.0,
            praise_heat: 0.0,
            bonding_base: BONDING_BASELINE,
            endorphin_base: ENDORPHIN_BASELINE,
            interruption_streak: 0,
            ignore_ticks: 0,
            probe_hits: 0,
        }
    }
}

fn hex_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for byte in text.bytes() {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn hex_decode(text: &str) -> Option<String> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let mut bytes = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().as_chunks::<2>().0 {
        let part = std::str::from_utf8(pair).ok()?;
        let value = u8::from_str_radix(part, 16).ok()?;
        bytes.push(value);
    }
    String::from_utf8(bytes).ok()
}

fn fmt_f32(value: f32) -> String {
    if value.is_finite() {
        format!("{:.4}", value.clamp(-100_000.0, 100_000.0))
    } else {
        "0.0000".to_owned()
    }
}

fn fmt_list(values: &[f32]) -> String {
    values
        .iter()
        .map(|value| fmt_f32(*value))
        .collect::<Vec<String>>()
        .join(",")
}

fn note_from_index(index: usize) -> SocialNote {
    match index {
        1 => SocialNote::PlayfulReproach,
        2 => SocialNote::VulnerableTears,
        3 => SocialNote::BoundaryStrike,
        4 => SocialNote::ColdIgnore,
        5 => SocialNote::ReturnToThought,
        6 => SocialNote::DemandingToBeHeard,
        7 => SocialNote::EmpathyForgiveness,
        8 => SocialNote::DirectConfrontation,
        9 => SocialNote::PatternBreak,
        10 => SocialNote::IdentityBoundary,
        11 => SocialNote::HumbleGrounded,
        12 => SocialNote::DeepBondingOpenness,
        _ => SocialNote::None,
    }
}

fn phase_from_index(index: usize) -> ThoughtPhase {
    match index {
        1 => ThoughtPhase::Folding,
        2 => ThoughtPhase::Searching,
        3 => ThoughtPhase::Melted,
        4 => ThoughtPhase::Dormant,
        _ => ThoughtPhase::Ordered,
    }
}

fn phase_index(phase: ThoughtPhase) -> usize {
    match phase {
        ThoughtPhase::Ordered => 0,
        ThoughtPhase::Folding => 1,
        ThoughtPhase::Searching => 2,
        ThoughtPhase::Melted => 3,
        ThoughtPhase::Dormant => 4,
    }
}

pub fn encode_extra(snapshot: &TrajectorySnapshot) -> String {
    let n = &snapshot.neuromod;
    let relational = [
        n.irritation_temp,
        n.vulnerability_charge,
        n.guardedness,
        n.genuine_care,
        n.praise_heat,
        n.bonding_base,
        n.endorphin_base,
    ];
    let state = [
        if snapshot.identity_guard {
            1.0_f32
        } else {
            0.0_f32
        },
        if snapshot.deep_bond_committed {
            1.0_f32
        } else {
            0.0_f32
        },
        snapshot.last_unresolved,
    ];
    let mut out = format!(
        " r={} q={},{},{},{},{} s={} u={}",
        fmt_list(&relational),
        n.interruption_streak,
        n.ignore_ticks,
        n.probe_hits,
        SocialNote::index(snapshot.last_social_note),
        phase_index(snapshot.last_phase),
        fmt_list(&state),
        snapshot.pending_millis
    );
    if !snapshot.pending_thought.is_empty() {
        let _ = write!(out, " h={}", hex_encode(&snapshot.pending_thought));
    }
    if !snapshot.recent_signatures.is_empty() {
        let sigs: Vec<String> = snapshot
            .recent_signatures
            .iter()
            .map(|value| format!("{value:016x}"))
            .collect();
        let _ = write!(out, " v={}", sigs.join(","));
    }
    out
}

fn parse_f32s(text: &str, expected: usize) -> Option<Vec<f32>> {
    let mut out = Vec::with_capacity(expected);
    for part in text.split(',') {
        let value = part.parse::<f32>().ok()?;
        if !value.is_finite() {
            return None;
        }
        out.push(value);
    }
    (out.len() == expected).then_some(out)
}

fn parse_u32s(text: &str, expected: usize) -> Option<Vec<u32>> {
    let mut out = Vec::with_capacity(expected);
    for part in text.split(',') {
        out.push(part.parse::<u32>().ok()?);
    }
    (out.len() == expected).then_some(out)
}

fn parse_sigs(text: &str) -> Option<Vec<u64>> {
    let mut out = Vec::new();
    for part in text.split(',').filter(|part| !part.is_empty()) {
        out.push(u64::from_str_radix(part, 16).ok()?);
        if out.len() > 16 {
            return None;
        }
    }
    Some(out)
}

pub fn decode_extra(body: &str) -> Option<ExtraState> {
    let mut extra = ExtraState::default();
    for token in body.split_whitespace() {
        let Some((key, value)) = token.split_once('=') else {
            continue;
        };
        match key {
            "r" => {
                let values = parse_f32s(value, 7)?;
                extra.irritation_temp = values[0];
                extra.vulnerability_charge = values[1];
                extra.guardedness = values[2];
                extra.genuine_care = values[3];
                extra.praise_heat = values[4];
                extra.bonding_base = values[5];
                extra.endorphin_base = values[6];
            }
            "q" => {
                let values = parse_u32s(value, 5)?;
                extra.interruption_streak = values[0];
                extra.ignore_ticks = values[1];
                extra.probe_hits = values[2];
                let note = usize::try_from(values[3]).unwrap_or(0);
                let phase = usize::try_from(values[4]).unwrap_or(0);
                extra.last_social_note = note_from_index(note);
                extra.last_phase = phase_from_index(phase);
            }
            "s" => {
                let values = parse_f32s(value, 3)?;
                extra.identity_guard = values[0] >= 0.5;
                extra.deep_bond_committed = values[1] >= 0.5;
                extra.last_unresolved = values[2].clamp(0.0, 1.0);
            }
            "u" => {
                extra.pending_millis = value.parse::<u64>().ok()?;
            }
            "h" => {
                extra.pending_thought = hex_decode(value)?;
            }
            "v" => {
                extra.recent_signatures = parse_sigs(value)?;
            }
            _ => {}
        }
    }
    Some(extra)
}

pub fn apply_extra(neuro: &mut NeuromodulatorState, extra: &ExtraState) {
    neuro.irritation_temp = extra.irritation_temp;
    neuro.vulnerability_charge = extra.vulnerability_charge;
    neuro.guardedness = extra.guardedness;
    neuro.genuine_care = extra.genuine_care;
    neuro.praise_heat = extra.praise_heat;
    neuro.bonding_base = extra.bonding_base;
    neuro.endorphin_base = extra.endorphin_base;
    neuro.interruption_streak = extra.interruption_streak;
    neuro.ignore_ticks = extra.ignore_ticks;
    neuro.probe_hits = extra.probe_hits;
}
