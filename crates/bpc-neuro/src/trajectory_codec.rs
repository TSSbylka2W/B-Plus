use crate::geodesic::GeodesicPoint;
use crate::neuromod::NeuromodulatorState;
use crate::semantic_topology::{Distortion, SemanticState};
use crate::trajectory::TrajectorySnapshot;
use crate::trajectory_distortion::{decode_distortion, encode_distortion};

const PREFIX: &str = "S1";

fn finite(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-100_000.0, 100_000.0)
    } else {
        0.0
    }
}

fn fmt_f32(value: f32) -> String {
    format!("{:.4}", finite(value))
}

fn fmt_list(values: &[f32]) -> String {
    values
        .iter()
        .map(|value| fmt_f32(*value))
        .collect::<Vec<String>>()
        .join(",")
}

fn fmt_count(value: u32) -> String {
    format!("{value}")
}

fn encode_neuro(snapshot: &TrajectorySnapshot) -> String {
    let n = &snapshot.neuromod;
    let values = [
        n.dopamine,
        n.norepinephrine,
        n.serotonin,
        n.arousal,
        n.endorphin,
        n.bonding,
        n.last_rpe,
        n.surprise,
        n.plasticity_boost,
        n.effort_memory,
        n.relief,
    ];
    format!(
        "d={} c={},{},{} p={} t={}",
        fmt_list(&values),
        fmt_count(n.frustration),
        fmt_count(n.burst_ticks),
        fmt_count(n.pain_ticks),
        fmt_f32(n.deception_pain),
        fmt_list(&snapshot.thought)
    )
}

fn encode_semantic(semantic: &SemanticState) -> String {
    let mut parts = vec![
        format!("{:016x}", semantic.history_hash),
        format!("{:016x}", semantic.topology_hash),
        format!("{:016x}", semantic.identity_trace),
        format!("{}", semantic.generation),
        format!("{}", semantic.total_losses),
    ];
    parts.push(fmt_list(&semantic.wound));
    parts.push(format!("{:.4}", semantic.memory_integrity.clamp(0.0, 1.0)));
    format!("m={} x={}", parts.join(","), encode_distortion(semantic))
}

fn encode_geodesic(snapshot: &TrajectorySnapshot) -> String {
    let Some(point) = snapshot.geodesic_point else {
        return String::new();
    };
    let Some(isomer) = snapshot.geodesic_isomer else {
        return String::new();
    };
    let mut parts = fmt_list(&point.as_array())
        .split(',')
        .map(str::to_owned)
        .collect::<Vec<String>>();
    parts.push(format!("{isomer:016x}"));
    format!(" g={}", parts.join(","))
}

pub fn encode(snapshot: &TrajectorySnapshot) -> String {
    let payload = crate::trajectory_compact::encode(snapshot);
    format!("{PREFIX} ~{payload}")
}

fn parse_f32s<const N: usize>(text: &str) -> Option<[f32; N]> {
    let mut out = [0.0_f32; N];
    let mut count = 0_usize;
    for part in text.split(',') {
        if count >= N {
            return None;
        }
        let value = part.parse::<f32>().ok()?;
        if !value.is_finite() {
            return None;
        }
        if let Some(slot) = out.get_mut(count) {
            *slot = value;
        }
        count = count.saturating_add(1);
    }
    (count == N).then_some(out)
}

fn parse_count(text: &str) -> Option<u32> {
    text.parse::<u32>().ok()
}

fn parse_u32s<const N: usize>(text: &str) -> Option<[u32; N]> {
    let mut out = [0_u32; N];
    let mut count = 0_usize;
    for part in text.split(',') {
        if count >= N {
            return None;
        }
        let value = parse_count(part)?;
        if let Some(slot) = out.get_mut(count) {
            *slot = value;
        }
        count = count.saturating_add(1);
    }
    (count == N).then_some(out)
}

fn parse_hex(text: &str) -> Option<u64> {
    u64::from_str_radix(text, 16).ok()
}

fn decode_semantic(text: &str) -> Option<SemanticState> {
    let mut parts = text.split(',');
    let history_hash = parse_hex(parts.next()?)?;
    let topology_hash = parse_hex(parts.next()?)?;
    let identity_trace = parse_hex(parts.next()?)?;
    let generation = parts.next()?.parse::<u64>().ok()?;
    let total_losses = parse_count(parts.next()?)?;
    let mut wound = [0.0_f32; 5];
    for slot in &mut wound {
        let value = parts.next()?.parse::<f32>().ok()?;
        if !value.is_finite() {
            return None;
        }
        *slot = value;
    }
    let memory_integrity = parts
        .next()
        .and_then(|value| value.parse::<f32>().ok())
        .filter(|value| value.is_finite())
        .unwrap_or(1.0)
        .clamp(0.0, 1.0);
    Some(SemanticState {
        history_hash,
        topology_hash,
        identity_trace,
        wound,
        losses: Vec::new(),
        total_losses,
        generation,
        distortion_milli: 0,
        distortion: None,
        memory_integrity,
    })
}

fn decode_geodesic(text: &str) -> Option<(Option<GeodesicPoint>, Option<u64>)> {
    let mut parts = text.split(',');
    let mut values = [0.0_f32; 5];
    for slot in &mut values {
        let value = parts.next()?.parse::<f32>().ok()?;
        if !value.is_finite() {
            return None;
        }
        *slot = value;
    }
    let isomer = parse_hex(parts.next()?)?;
    Some((
        Some(GeodesicPoint {
            activation: values[0],
            flow: values[1],
            entropy_suppression: values[2],
            reflection: values[3],
            exploration: values[4],
        }),
        Some(isomer),
    ))
}

pub fn decode(text: &str) -> Option<TrajectorySnapshot> {
    let body = text.trim().strip_prefix(PREFIX)?.trim();
    if let Some(payload) = body.strip_prefix('~') {
        return crate::trajectory_compact::decode(payload);
    }
    decode_legacy(body)
}

fn decode_legacy(body: &str) -> Option<TrajectorySnapshot> {
    let mut neuro_values: Option<[f32; 11]> = None;
    let mut counts: Option<[u32; 3]> = None;
    let mut deception_pain = 0.0_f32;
    let mut thought: Option<[f32; 8]> = None;
    let mut semantic: Option<SemanticState> = None;
    let mut distortion: Option<(i32, Option<Distortion>)> = None;
    let mut point: Option<GeodesicPoint> = None;
    let mut isomer: Option<u64> = None;
    for token in body.split_whitespace() {
        let (key, value) = token.split_once('=')?;
        match key {
            "d" => neuro_values = Some(parse_f32s::<11>(value)?),
            "c" => counts = Some(parse_u32s::<3>(value)?),
            "p" => {
                let parsed = value.parse::<f32>().ok()?;
                if !parsed.is_finite() {
                    return None;
                }
                deception_pain = parsed.clamp(0.0, 1.0);
            }
            "t" => thought = Some(parse_f32s::<8>(value)?),
            "m" => semantic = Some(decode_semantic(value)?),
            "x" => distortion = Some(decode_distortion(value)?),
            "g" => {
                let (parsed_point, parsed_isomer) = decode_geodesic(value)?;
                point = parsed_point;
                isomer = parsed_isomer;
            }
            _ => {}
        }
    }
    let v = neuro_values?;
    let c = counts?;
    let mut semantic = semantic?;
    let extra = crate::trajectory_relational_codec::decode_extra(body)?;
    let mut neuromod = NeuromodulatorState {
        dopamine: v[0],
        norepinephrine: v[1],
        serotonin: v[2],
        arousal: v[3],
        endorphin: v[4],
        bonding: v[5],
        last_rpe: v[6],
        surprise: v[7],
        plasticity_boost: v[8],
        effort_memory: v[9],
        relief: v[10],
        deception_pain,
        frustration: c[0],
        burst_ticks: c[1],
        pain_ticks: c[2],
        ..NeuromodulatorState::default()
    };
    crate::trajectory_relational_codec::apply_extra(&mut neuromod, &extra);
    if let Some((milli, record)) = distortion {
        semantic.distortion_milli = milli;
        semantic.distortion = record;
    }
    Some(TrajectorySnapshot {
        neuromod,
        thought: thought?,
        semantic,
        geodesic_point: point,
        geodesic_isomer: isomer,
        greeting_omission: false,
        last_social_note: extra.last_social_note,
        identity_guard: extra.identity_guard,
        deep_bond_committed: extra.deep_bond_committed,
        pending_thought: extra.pending_thought,
        pending_millis: extra.pending_millis,
        last_unresolved: extra.last_unresolved,
        last_phase: extra.last_phase,
        recent_signatures: extra.recent_signatures,
        presence: crate::mind_systems::presence::PresenceState::new(),
    })
}
