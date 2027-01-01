use crate::geodesic::{GeodesicPoint, ThoughtPhase};
use crate::mind_systems::presence::PresenceState;
use crate::neuromod::NeuromodulatorState;
use crate::semantic_topology::SemanticState;
use crate::social_note::SocialNote;
use crate::state_tensor::THOUGHT_DIM;
use crate::trajectory::TrajectorySnapshot;
use crate::trajectory_base64;
use crate::trajectory_binary::{Reader, Writer};
use crate::trajectory_presence::{decode_presence, encode_presence};

const VERSION: u8 = 3;
const PENDING_LIMIT: usize = 80;
const SIGNATURE_LIMIT: usize = 2;

fn encode_neuro(writer: &mut Writer, neuro: &NeuromodulatorState) {
    let values = [
        neuro.dopamine,
        neuro.norepinephrine,
        neuro.serotonin,
        neuro.arousal,
        neuro.endorphin,
        neuro.bonding,
        neuro.last_rpe,
        neuro.surprise,
        neuro.plasticity_boost,
        neuro.effort_memory,
        neuro.relief,
        neuro.deception_pain,
    ];
    for value in values {
        writer.milli(value);
    }
    writer.count(neuro.frustration);
    writer.count(neuro.burst_ticks);
    writer.count(neuro.pain_ticks);
}

fn encode_semantic(writer: &mut Writer, semantic: &SemanticState) {
    writer.u64(semantic.history_hash);
    writer.u64(semantic.topology_hash);
    writer.u64(semantic.identity_trace);
    writer.u64(semantic.generation);
    writer.u32(semantic.total_losses);
    writer.i32(semantic.distortion_milli);
    for value in semantic.wound {
        writer.milli(value);
    }
    writer.milli(semantic.memory_integrity);
}

fn encode_relational(writer: &mut Writer, snapshot: &TrajectorySnapshot) {
    let neuro = &snapshot.neuromod;
    let values = [
        neuro.irritation_temp,
        neuro.vulnerability_charge,
        neuro.guardedness,
        neuro.genuine_care,
        neuro.praise_heat,
        neuro.bonding_base,
        neuro.endorphin_base,
    ];
    for value in values {
        writer.milli(value);
    }
    writer.count(neuro.interruption_streak);
    writer.count(neuro.ignore_ticks);
    writer.count(neuro.probe_hits);
    writer.u8(u8::try_from(SocialNote::index(snapshot.last_social_note)).unwrap_or(0));
    writer.u8(phase_index(snapshot.last_phase));
    writer.bool(snapshot.identity_guard);
    writer.bool(snapshot.deep_bond_committed);
    writer.bool(snapshot.greeting_omission);
    writer.milli(snapshot.last_unresolved);
    writer.u64(snapshot.pending_millis);
    writer.text(&snapshot.pending_thought, PENDING_LIMIT);
    let skip = snapshot.recent_signatures.len().saturating_sub(SIGNATURE_LIMIT);
    let signatures: Vec<u64> = snapshot
        .recent_signatures
        .iter()
        .skip(skip)
        .take(SIGNATURE_LIMIT)
        .copied()
        .collect();
    writer.u8(u8::try_from(signatures.len()).unwrap_or(0));
    for signature in signatures {
        writer.u64(signature);
    }
}

fn phase_index(phase: ThoughtPhase) -> u8 {
    match phase {
        ThoughtPhase::Ordered => 0,
        ThoughtPhase::Folding => 1,
        ThoughtPhase::Searching => 2,
        ThoughtPhase::Melted => 3,
        ThoughtPhase::Dormant => 4,
    }
}

fn phase_from_index(index: u8) -> ThoughtPhase {
    match index {
        1 => ThoughtPhase::Folding,
        2 => ThoughtPhase::Searching,
        3 => ThoughtPhase::Melted,
        4 => ThoughtPhase::Dormant,
        _ => ThoughtPhase::Ordered,
    }
}

pub fn encode(snapshot: &TrajectorySnapshot) -> String {
    let mut writer = Writer::new();
    writer.u8(VERSION);
    encode_neuro(&mut writer, &snapshot.neuromod);
    for value in snapshot.thought {
        writer.milli(value);
    }
    encode_semantic(&mut writer, &snapshot.semantic);
    writer.bool(snapshot.geodesic_point.is_some());
    writer.bool(snapshot.geodesic_isomer.is_some());
    if let Some(point) = snapshot.geodesic_point {
        for value in point.as_array() {
            writer.milli(value);
        }
    }
    writer.u64(snapshot.geodesic_isomer.unwrap_or(0));
    encode_relational(&mut writer, snapshot);
    encode_presence(&mut writer, &snapshot.presence);
    trajectory_base64::encode(&writer.finish())
}

fn decode_neuro(reader: &mut Reader<'_>) -> Option<NeuromodulatorState> {
    let values = reader.floats::<12>()?;
    let frustration = u32::from(reader.u16()?);
    let burst_ticks = u32::from(reader.u16()?);
    let pain_ticks = u32::from(reader.u16()?);
    Some(NeuromodulatorState {
        dopamine: values[0],
        norepinephrine: values[1],
        serotonin: values[2],
        arousal: values[3],
        endorphin: values[4],
        bonding: values[5],
        last_rpe: values[6],
        surprise: values[7],
        plasticity_boost: values[8],
        effort_memory: values[9],
        relief: values[10],
        deception_pain: values[11],
        frustration,
        burst_ticks,
        pain_ticks,
        ..NeuromodulatorState::default()
    })
}

fn decode_semantic(reader: &mut Reader<'_>, has_integrity: bool) -> Option<SemanticState> {
    let history_hash = reader.u64()?;
    let topology_hash = reader.u64()?;
    let identity_trace = reader.u64()?;
    let generation = reader.u64()?;
    let total_losses = reader.u32()?;
    let distortion_milli = reader.i32()?;
    let wound = reader.floats::<5>()?;
    let memory_integrity = if has_integrity {
        reader.milli()?
    } else {
        1.0
    };
    Some(SemanticState {
        history_hash,
        topology_hash,
        identity_trace,
        wound,
        losses: Vec::new(),
        total_losses,
        generation,
        distortion_milli,
        distortion: None,
        memory_integrity,
    })
}

fn decode_relational(
    reader: &mut Reader<'_>,
    snapshot: &mut TrajectorySnapshot,
) -> Option<()> {
    let values = reader.floats::<7>()?;
    snapshot.neuromod.irritation_temp = values[0];
    snapshot.neuromod.vulnerability_charge = values[1];
    snapshot.neuromod.guardedness = values[2];
    snapshot.neuromod.genuine_care = values[3];
    snapshot.neuromod.praise_heat = values[4];
    snapshot.neuromod.bonding_base = values[5];
    snapshot.neuromod.endorphin_base = values[6];
    snapshot.neuromod.interruption_streak = u32::from(reader.u16()?);
    snapshot.neuromod.ignore_ticks = u32::from(reader.u16()?);
    snapshot.neuromod.probe_hits = u32::from(reader.u16()?);
    snapshot.last_social_note = note_from_index(reader.u8()?);
    snapshot.last_phase = phase_from_index(reader.u8()?);
    snapshot.identity_guard = reader.bool()?;
    snapshot.deep_bond_committed = reader.bool()?;
    snapshot.greeting_omission = reader.bool()?;
    snapshot.last_unresolved = reader.milli()?;
    snapshot.pending_millis = reader.u64()?;
    snapshot.pending_thought = reader.text()?;
    let count = usize::from(reader.u8()?);
    if count > SIGNATURE_LIMIT {
        return None;
    }
    let mut signatures = Vec::with_capacity(count);
    for _ in 0..count {
        signatures.push(reader.u64()?);
    }
    snapshot.recent_signatures = signatures;
    Some(())
}

fn note_from_index(index: u8) -> SocialNote {
    match usize::from(index) {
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

pub fn decode(payload: &str) -> Option<TrajectorySnapshot> {
    let bytes = trajectory_base64::decode(payload)?;
    let mut reader = Reader::new(&bytes);
    let version = reader.u8()?;
    if version != 1 && version != 2 && version != VERSION {
        return None;
    }
    let neuromod = decode_neuro(&mut reader)?;
    let thought = reader.floats::<THOUGHT_DIM>()?;
    let semantic = decode_semantic(&mut reader, version >= 2)?;
    let has_point = reader.bool()?;
    let has_isomer = reader.bool()?;
    let point = if has_point {
        let values = reader.floats::<5>()?;
        Some(GeodesicPoint {
            activation: values[0],
            flow: values[1],
            entropy_suppression: values[2],
            reflection: values[3],
            exploration: values[4],
        })
    } else {
        None
    };
    let isomer = reader.u64()?;
    let mut snapshot = TrajectorySnapshot {
        neuromod,
        thought,
        semantic,
        geodesic_point: point,
        geodesic_isomer: has_isomer.then_some(isomer),
        greeting_omission: false,
        last_social_note: SocialNote::None,
        identity_guard: false,
        deep_bond_committed: false,
        pending_thought: String::new(),
        pending_millis: 0,
        last_unresolved: 0.0,
        last_phase: ThoughtPhase::Ordered,
        recent_signatures: Vec::new(),
        presence: PresenceState::new(),
    };
    decode_relational(&mut reader, &mut snapshot)?;
    if version >= 3 {
        snapshot.presence = decode_presence(&mut reader)?;
    }
    Some(snapshot)
}
