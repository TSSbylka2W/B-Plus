use crate::state_tensor::{MEMORY_DIM, MEMORY_SLOTS, THOUGHT_DIM, embed_memory};
use bpc_vault::Node;
use std::path::Path;

pub const DMN_RESONANCE_THRESHOLD: f32 = 0.55;
pub const DMN_THERMAL_GAIN: f32 = 0.25;
pub const DMN_IDLE_BONUS: f32 = 0.12;
pub const DMN_MAX_MEMORIES: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpontaneousKind {
    Question,
    Insight,
    Initiative,
    Contradiction,
}

impl SpontaneousKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Question => "question",
            Self::Insight => "insight",
            Self::Initiative => "initiative",
            Self::Contradiction => "contradiction",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpontaneousThought {
    pub kind: SpontaneousKind,
    pub resonance: f32,
    pub noise: f32,
    pub urgency: f32,
    pub memory_id: String,
    pub text: String,
}

fn mix64(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

pub fn hash_noise(seed: u64) -> f32 {
    let bits = (mix64(seed) >> 32) & 0xffff;
    let small = u16::try_from(bits).unwrap_or(0);
    f32::from(small) / 65535.0
}

pub fn resonance(thought: &[f32; THOUGHT_DIM], memory: &[f32; MEMORY_DIM]) -> f32 {
    let mut dot = 0.0_f32;
    let mut thought_norm = 0.0_f32;
    let mut memory_norm = 0.0_f32;
    for index in 0..MEMORY_DIM {
        let left = thought.get(index).copied().unwrap_or(0.0);
        let right = memory.get(index).copied().unwrap_or(0.0);
        dot = left.mul_add(right, dot);
        thought_norm = left.mul_add(left, thought_norm);
        memory_norm = right.mul_add(right, memory_norm);
    }
    if thought_norm <= 1.0e-6 || memory_norm <= 1.0e-6 {
        return 0.0;
    }
    let cosine = dot / (thought_norm.sqrt() * memory_norm.sqrt());
    cosine.abs().clamp(0.0, 1.0)
}

fn memory_snippet(node: &Node) -> String {
    let story = node
        .body
        .split("story=")
        .nth(1)
        .unwrap_or(node.body.as_str());
    story.trim().chars().take(56).collect()
}

fn compose_text(kind: SpontaneousKind, node: &Node) -> String {
    let snippet = memory_snippet(node);
    match kind {
        SpontaneousKind::Question => {
            format!("Вспомнилось: {snippet}. Как ты сейчас на самом деле?")
        }
        SpontaneousKind::Insight => {
            format!("Кажется, это связано с тем, что было: {snippet}. Я вдруг увидела связь.")
        }
        SpontaneousKind::Initiative => {
            format!("Я сама о тебе подумала: {snippet}. Ты ещё здесь?")
        }
        SpontaneousKind::Contradiction => {
            format!("Противоречие в памяти: {snippet}. Что верно сейчас?")
        }
    }
}

pub fn collide(
    thought: &[f32; THOUGHT_DIM],
    memory: &[f32; MEMORY_DIM],
    node: &Node,
    noise: f32,
    idle: bool,
) -> Option<SpontaneousThought> {
    let level = noise.clamp(0.0, 1.0);
    let similarity = resonance(thought, memory);
    let bonus = if idle { DMN_IDLE_BONUS } else { 0.0 };
    let drive = similarity + level.mul_add(DMN_THERMAL_GAIN, bonus);
    if drive < DMN_RESONANCE_THRESHOLD {
        return None;
    }
    let kind = if similarity > 0.85 && level > 0.5 {
        SpontaneousKind::Initiative
    } else if similarity > 0.65 {
        SpontaneousKind::Insight
    } else {
        SpontaneousKind::Question
    };
    let urgency = level.mul_add(0.3, similarity * 0.7).clamp(0.0, 1.0);
    Some(SpontaneousThought {
        kind,
        resonance: similarity,
        noise: level,
        urgency,
        memory_id: node.id.clone(),
        text: compose_text(kind, node),
    })
}

#[derive(Clone, Debug)]
pub struct DefaultModeNetwork {
    tick: u64,
    thermal: f32,
    spontaneous_count: u32,
}

impl Default for DefaultModeNetwork {
    fn default() -> Self {
        Self {
            tick: 0,
            thermal: 0.35,
            spontaneous_count: 0,
        }
    }
}

impl DefaultModeNetwork {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn thermal(&self) -> f32 {
        self.thermal
    }

    pub fn spontaneous_count(&self) -> u32 {
        self.spontaneous_count
    }

    fn thought_bits(thought: &[f32; THOUGHT_DIM]) -> u64 {
        let mut hash = 0x9e37_79b9_7f4a_7c15_u64;
        for value in thought {
            let bits = value.to_bits();
            hash ^= u64::from(bits);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }

    fn pick(nodes: &[Node], seed: u64) -> Option<&Node> {
        if nodes.is_empty() {
            return None;
        }
        let len = u64::try_from(nodes.len()).unwrap_or(1).max(1);
        let index = usize::try_from(seed % len).unwrap_or(0);
        nodes.get(index)
    }

    pub fn tick(
        &mut self,
        root: &Path,
        thought: &[f32; THOUGHT_DIM],
        memory_trace: &[[f32; MEMORY_DIM]; MEMORY_SLOTS],
        memory_ids: &[String],
        idle: bool,
        now_millis: u64,
    ) -> Option<SpontaneousThought> {
        self.tick = self.tick.wrapping_add(1);
        let seed = now_millis.wrapping_add(self.tick.wrapping_mul(0x9e37_79b9_7f4a_7c15))
            ^ Self::thought_bits(thought);
        let noise = hash_noise(seed);
        if idle {
            self.thermal = (self.thermal + 0.08).min(1.0);
        } else {
            self.thermal = (self.thermal * 0.92).max(0.1);
        }
        let nodes: Vec<Node> = bpc_vault::timeline(root, DMN_MAX_MEMORIES.saturating_mul(4))
            .into_iter()
            .filter(|node| !crate::trajectory::is_state_snapshot(node))
            .take(DMN_MAX_MEMORIES)
            .collect();
        if let Some(thought) = crate::dmn_contradiction::scan_contradictions(&nodes) {
            self.spontaneous_count = self.spontaneous_count.saturating_add(1);
            return Some(thought);
        }
        let node = Self::pick(&nodes, mix64(seed))?;
        let embedded = embed_memory(std::slice::from_ref(node))[0];
        let memory = memory_trace
            .iter()
            .zip(memory_ids.iter())
            .find(|(_, id)| id.as_str() == node.id.as_str())
            .map_or(embedded, |(slot, _)| *slot);
        let boosted_noise = (noise + self.thermal.mul_add(0.15, 0.0)).min(1.0);
        let result = collide(thought, &memory, node, boosted_noise, idle)?;
        self.spontaneous_count = self.spontaneous_count.saturating_add(1);
        Some(result)
    }
}
