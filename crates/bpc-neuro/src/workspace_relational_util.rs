use std::fmt::Write as _;

use crate::inbound_audit;
use crate::neuromod::{FRUSTRATION_PAIN_THRESHOLD, NeuromodulatorState};
use crate::workspace_relational::RelationalInputs;

pub fn clip_text(text: &str, limit: usize) -> String {
    text.trim().chars().take(limit).collect()
}

pub fn continuation(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "продолжаю",
        "дальше",
        "договори",
        "слушаю",
        "рассказывай",
        "давай",
        "понял",
        "поняла",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

pub fn grounding_fact(facts: &str, neuromod: &NeuromodulatorState) -> String {
    if !facts.trim().is_empty() {
        return clip_text(facts, 160);
    }
    format!(
        "реальные метрики: bonding={:.2}, pain_ticks={}, frustration={}",
        neuromod.bonding, neuromod.pain_ticks, neuromod.frustration
    )
}

pub fn collect_facts(input: &RelationalInputs<'_>, neuromod: &NeuromodulatorState) -> String {
    let mut items = input.recalled.to_vec();
    for node in input.life_nodes.iter().take(3) {
        items.push(format!("{} {}", node.title, node.body));
    }
    let mut facts = inbound_audit::build_facts(input.events, &items);
    if neuromod.is_pain() || neuromod.frustration >= FRUSTRATION_PAIN_THRESHOLD {
        let _ = write!(
            facts,
            " | pain={} frustration={}",
            u8::from(neuromod.is_pain()),
            neuromod.frustration
        );
    }
    facts
}
