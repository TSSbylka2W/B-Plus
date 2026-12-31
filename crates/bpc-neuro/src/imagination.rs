use crate::dmn::{SpontaneousThought, resonance};
use crate::neuromod::NeuromodulatorState;
use crate::priming::PrimedMemory;
use crate::state_tensor::{THOUGHT_DIM, embed_memory};
use bpc_vault::Node;
use std::path::Path;

pub const IMAGINATION_THRESHOLD: f32 = 0.42;
pub const IMAGINATION_IDLE_BONUS: f32 = 0.06;
pub const IMAGINATION_PRIMED_BONUS: f32 = 0.30;
pub const IMAGINATION_SPONTANEOUS_BONUS: f32 = 0.22;
pub const IMAGINATION_COOLDOWN_MILLIS: u64 = 8_000;
pub const IMAGINATION_MAX_MEMORIES: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SceneKind {
    Replay,
    Blend,
    Counterfactual,
}

impl SceneKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Replay => "replay",
            Self::Blend => "blend",
            Self::Counterfactual => "counterfactual",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImaginedScene {
    pub kind: SceneKind,
    pub title: String,
    pub memory_id: String,
    pub partner_id: String,
    pub coherence_milli: i32,
    pub novelty_milli: i32,
    pub valence_milli: i32,
    pub narrative: String,
    pub at_millis: u64,
}

fn clamp_milli(value: f32) -> i32 {
    let clean = if value.is_finite() { value } else { 0.0 };
    format!("{:.0}", clean.clamp(-1.0, 1.0) * 1000.0)
        .parse::<i32>()
        .unwrap_or(0)
}

fn story_of(node: &Node) -> String {
    let body = node.body.split("story=").nth(1).unwrap_or(node.body.as_str());
    body.trim()
        .replace('\n', " ")
        .chars()
        .take(88)
        .collect()
}

fn mood_label(emotion: f32) -> &'static str {
    if emotion > 0.28 {
        "теплом"
    } else if emotion < -0.28 {
        "тревогой"
    } else {
        "тихой ясностью"
    }
}

fn compose(
    kind: SceneKind,
    anchor: &Node,
    partner: Option<&Node>,
    emotion: f32,
) -> String {
    let first = story_of(anchor);
    match (kind, partner) {
        (SceneKind::Blend, Some(other)) => format!(
            "Воображение связывает «{}» и «{}»: {} … {}",
            anchor.title,
            other.title,
            first,
            story_of(other)
        ),
        (SceneKind::Counterfactual, Some(other)) => format!(
            "А что если посмотреть иначе: «{}» — {}; рядом возникает «{}» — {}.",
            anchor.title,
            first,
            other.title,
            story_of(other)
        ),
        _ => format!(
            "Внутренний образ: «{}» — {}. Сейчас это отзывается {}.",
            anchor.title,
            first,
            mood_label(emotion)
        ),
    }
}

fn emotional_valence(neuromod: &NeuromodulatorState) -> f32 {
    let dopamine = (neuromod.dopamine - 0.5) * 0.8;
    let serotonin = (neuromod.serotonin - 0.6) * 0.5;
    let endorphin = (neuromod.endorphin - 0.15) * 0.5;
    let bonding = (neuromod.bonding - 0.3) * 0.4;
    (dopamine + serotonin + endorphin + bonding).clamp(-1.0, 1.0)
}

fn memory_score(
    node: &Node,
    thought: &[f32; THOUGHT_DIM],
    primed: Option<&PrimedMemory>,
    spontaneous: Option<&SpontaneousThought>,
) -> f32 {
    let slot = embed_memory(std::slice::from_ref(node))[0];
    let mut score = resonance(thought, &slot);
    if primed.is_some_and(|item| item.node_id == node.id) {
        score += IMAGINATION_PRIMED_BONUS;
    }
    if spontaneous.is_some_and(|item| item.memory_id == node.id) {
        score += IMAGINATION_SPONTANEOUS_BONUS;
    }
    score
}

fn partner_index(nodes: &[Node], anchor: usize, tick: u64) -> Option<usize> {
    if nodes.len() <= 1 {
        return None;
    }
    let len = u64::try_from(nodes.len()).unwrap_or(1).max(1);
    let offset = 1_u64 + (tick % (len.saturating_sub(1)));
    let shift = usize::try_from(offset).unwrap_or(1);
    Some((anchor + shift) % nodes.len())
}

fn pick_best(
    nodes: &[Node],
    thought: &[f32; THOUGHT_DIM],
    primed: Option<&PrimedMemory>,
    spontaneous: Option<&SpontaneousThought>,
) -> Option<(usize, f32)> {
    let mut best: Option<(usize, f32)> = None;
    for (index, node) in nodes.iter().enumerate() {
        let score = memory_score(node, thought, primed, spontaneous);
        if best.is_none_or(|(_, current)| score > current) {
            best = Some((index, score));
        }
    }
    best
}

pub struct ImaginationInput<'a> {
    pub root: &'a Path,
    pub thought: &'a [f32; THOUGHT_DIM],
    pub neuromod: &'a NeuromodulatorState,
    pub primed: Option<&'a PrimedMemory>,
    pub spontaneous: Option<&'a SpontaneousThought>,
    pub idle: bool,
    pub now_millis: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Imagination {
    tick: u64,
    last_surfaced_millis: u64,
    last_memory: String,
    scenes: u32,
}

impl Imagination {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scenes(&self) -> u32 {
        self.scenes
    }

    pub fn observe(&mut self, input: &ImaginationInput<'_>) -> Option<ImaginedScene> {
        let now_millis = input.now_millis;
        if self.last_surfaced_millis != 0
            && now_millis.saturating_sub(self.last_surfaced_millis)
                < IMAGINATION_COOLDOWN_MILLIS
        {
            return None;
        }
        let mut nodes = bpc_vault::timeline(input.root, IMAGINATION_MAX_MEMORIES);
        nodes.retain(|node| {
            !node.body.contains("context=identity_trace")
                && !node.body.contains("context=autobiography")
                && !node.body.contains("context=belief_revision")
        });
        if nodes.is_empty() {
            return None;
        }
        self.tick = self.tick.wrapping_add(1);
        let (anchor_index, anchor_score) =
            pick_best(&nodes, input.thought, input.primed, input.spontaneous)?;
        let emotion = emotional_valence(input.neuromod);
        let idle_bonus = if input.idle {
            IMAGINATION_IDLE_BONUS
        } else {
            0.0
        };
        let drive = emotion.abs().mul_add(0.08, anchor_score + idle_bonus);
        if drive < IMAGINATION_THRESHOLD {
            return None;
        }
        let anchor = nodes.get(anchor_index)?;
        if anchor.id == self.last_memory {
            return None;
        }
        let partner = partner_index(&nodes, anchor_index, self.tick)
            .and_then(|index| nodes.get(index));
        let flagged = input.primed.is_some_and(|item| item.node_id == anchor.id)
            || input
                .spontaneous
                .is_some_and(|item| item.memory_id == anchor.id);
        let kind = if flagged && partner.is_some() {
            SceneKind::Blend
        } else if anchor_score >= 0.72 || partner.is_none() {
            SceneKind::Replay
        } else {
            SceneKind::Counterfactual
        };
        let narrative = compose(kind, anchor, partner, emotion);
        let partner_id = partner.map_or_else(String::new, |node| node.id.clone());
        let scene = ImaginedScene {
            kind,
            title: anchor.title.clone(),
            memory_id: anchor.id.clone(),
            partner_id,
            coherence_milli: clamp_milli(anchor_score),
            novelty_milli: clamp_milli(1.0 - anchor_score.clamp(0.0, 1.0)),
            valence_milli: clamp_milli(emotion),
            narrative,
            at_millis: now_millis,
        };
        self.last_surfaced_millis = now_millis;
        self.last_memory.clone_from(&anchor.id);
        self.scenes = self.scenes.saturating_add(1);
        Some(scene)
    }
}

#[cfg(test)]
#[path = "imagination_tests.rs"]
mod tests;
