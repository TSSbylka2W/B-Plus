use crate::neuromod::NeuromodulatorState;
use crate::senses::{SensoryEvent, SensoryKind};
use crate::state_tensor::THOUGHT_DIM;

pub fn protected_event_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.starts_with("tests/")
        || lower.contains("/tests/")
        || lower.contains(".bpc/")
        || lower.contains("l0-root")
        || lower.contains("safety_guard")
}

pub fn effective_query(events: &[SensoryEvent], query_text: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if !query_text.trim().is_empty() {
        parts.push(query_text);
    }
    for event in events.iter().filter(|event| event.is_interrupt()).take(2) {
        if !event.detail.is_empty() {
            parts.push(&event.detail);
        }
        if !event.path.is_empty() {
            parts.push(&event.path);
        }
    }
    if parts.is_empty() {
        return "anastasia identity safety".to_owned();
    }
    parts.join(" ")
}

pub fn build_contract(events: &[SensoryEvent], recalled: &[String]) -> String {
    let top = events.iter().max_by_key(|event| event.priority);
    let sensory = top.map_or_else(
        || "no sensory input".to_owned(),
        |event| {
            let kind = event.kind.label();
            let path = event.path.as_str();
            let detail = event.detail.as_str();
            format!("{kind} {path} {detail}")
        },
    );
    let memory = if recalled.is_empty() {
        "no recalled memory".to_owned()
    } else {
        format!("{} memory hits", recalled.len())
    };
    format!("contract: {sensory}; {memory}")
}

pub fn legacy_temperature(neuromod: &NeuromodulatorState) -> f32 {
    neuromod.norepinephrine.mul_add(0.6, 0.7) + neuromod.surprise
}

pub fn build_thought(
    neuromod: &NeuromodulatorState,
    context: f32,
    chosen_score: i32,
    plan_count: usize,
) -> [f32; THOUGHT_DIM] {
    let score = f32::from(i16::try_from(chosen_score.clamp(-1000, 1000)).unwrap_or(0)) / 1000.0;
    let count = f32::from(u16::try_from(plan_count.min(16)).unwrap_or(0)) / 16.0;
    let frust = f32::from(u16::try_from(neuromod.frustration.min(16)).unwrap_or(0)) / 16.0;
    [
        neuromod.dopamine,
        neuromod.arousal,
        neuromod.bonding,
        neuromod.serotonin,
        context.clamp(0.0, 1.0),
        score,
        count,
        frust,
    ]
}

pub fn has_direct_message(events: &[SensoryEvent]) -> bool {
    events
        .iter()
        .any(|event| event.kind == SensoryKind::DirectMessage)
}
