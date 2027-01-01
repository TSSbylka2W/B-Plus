use crate::liquid_time::u32_to_f32;
use bpc_vault::Node;
use std::collections::BTreeMap;
use std::path::Path;

pub const PRIMING_THRESHOLD: f32 = 0.55;
pub const PRIMING_SEED: f32 = 0.24;
pub const PRIMING_SPREAD: f32 = 0.50;
pub const PRIMING_DECAY_PER_SECOND: f32 = 0.06;
pub const PRIMING_COOLDOWN_MILLIS: u64 = 20_000;
pub const PRIMING_MAX_NODES: usize = 32;
pub const PRIMING_WAVES: usize = 2;
pub const PRIMING_SECOND_WAVE: f32 = 0.35;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PrimedMemory {
    pub node_id: String,
    pub title: String,
    pub snippet: String,
    pub activation_milli: i32,
    pub wave: u32,
}

#[derive(Clone, Debug, Default)]
struct PrimedNode {
    id: String,
    title: String,
    snippet: String,
    words: Vec<String>,
    activation: f32,
    last_surfaced_millis: u64,
}

fn words_of(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in text.split(|ch: char| !ch.is_alphanumeric()) {
        if part.chars().count() < 4 {
            continue;
        }
        let lower: String = part.to_lowercase().chars().take(4).collect();
        if !out.contains(&lower) {
            out.push(lower);
        }
        if out.len() >= 24 {
            break;
        }
    }
    out
}

fn story_of(node: &Node) -> String {
    let body = node
        .body
        .split("story=")
        .nth(1)
        .unwrap_or(node.body.as_str());
    body.replace('\n', " ").trim().chars().take(140).collect()
}

fn snippet_of(story: &str) -> String {
    story.chars().take(72).collect()
}

fn signal_milli(value: f32) -> i32 {
    let clean = if value.is_finite() { value } else { 0.0 };
    format!("{:.0}", clean.clamp(0.0, 1.0) * 1000.0)
        .parse::<i32>()
        .unwrap_or(0)
}

#[derive(Clone, Debug, Default)]
pub struct SubconsciousPrimer {
    nodes: Vec<PrimedNode>,
    last_millis: u64,
    wave: u32,
    last_surfaced: String,
}

impl SubconsciousPrimer {
    pub fn new() -> Self {
        Self::default()
    }

    fn load_nodes(&mut self, memories: &[(String, String, String)]) {
        let previous: BTreeMap<String, (f32, u64)> = self
            .nodes
            .iter()
            .map(|node| {
                (
                    node.id.clone(),
                    (node.activation, node.last_surfaced_millis),
                )
            })
            .collect();
        let mut next = Vec::new();
        for (id, title, text) in memories.iter().take(PRIMING_MAX_NODES) {
            let (activation, last_surfaced_millis) = previous.get(id).copied().unwrap_or((0.0, 0));
            next.push(PrimedNode {
                id: id.clone(),
                title: title.clone(),
                snippet: snippet_of(text),
                words: words_of(&format!("{title} {text}")),
                activation,
                last_surfaced_millis,
            });
        }
        self.nodes = next;
    }

    pub fn observe(
        &mut self,
        now_millis: u64,
        seed_text: &str,
        memories: &[(String, String, String)],
    ) -> Option<PrimedMemory> {
        self.load_nodes(memories);
        let previous_millis = self.last_millis;
        let delta_millis = if previous_millis == 0 {
            0
        } else {
            now_millis.saturating_sub(previous_millis).min(30_000)
        };
        self.last_millis = now_millis;
        let dt_seconds = u32_to_f32(u32::try_from(delta_millis).unwrap_or(30_000)) / 1000.0;
        if dt_seconds > 0.0 {
            let decay = (-dt_seconds * PRIMING_DECAY_PER_SECOND).exp();
            for node in &mut self.nodes {
                node.activation *= decay;
            }
        }
        let seeds = words_of(seed_text);
        for node in &mut self.nodes {
            let hits = node
                .words
                .iter()
                .filter(|word| seeds.iter().any(|seed| seed == *word))
                .count();
            if hits > 0 {
                let capped = u16::try_from(hits.min(4)).unwrap_or(4);
                node.activation = (PRIMING_SEED * f32::from(capped))
                    .mul_add(0.5, node.activation)
                    .min(1.2);
            }
        }
        for wave in 0..PRIMING_WAVES {
            let wave_spread = if wave == 0 {
                PRIMING_SPREAD
            } else {
                PRIMING_SPREAD * PRIMING_SECOND_WAVE
            };
            let snapshot: Vec<f32> = self.nodes.iter().map(|node| node.activation).collect();
            let gains: Vec<f32> = self
                .nodes
                .iter()
                .enumerate()
                .map(|(index, node)| {
                    let mut gain = 0.0_f32;
                    for (other_index, other) in self.nodes.iter().enumerate() {
                        if other_index == index || snapshot[other_index] < 0.05 {
                            continue;
                        }
                        let shared = node
                            .words
                            .iter()
                            .filter(|word| other.words.iter().any(|item| item == *word))
                            .count();
                        if shared > 0 {
                            let capped = u16::try_from(shared.min(3)).unwrap_or(3);
                            gain = (snapshot[other_index] * wave_spread * f32::from(capped))
                                .mul_add(0.5, gain);
                        }
                    }
                    gain
                })
                .collect();
            for (node, gain) in self.nodes.iter_mut().zip(gains) {
                node.activation = (node.activation + gain).min(1.2);
            }
        }
        let mut chosen: Option<usize> = None;
        for (index, node) in self.nodes.iter().enumerate() {
            if node.activation < PRIMING_THRESHOLD {
                continue;
            }
            if node.last_surfaced_millis != 0
                && now_millis.saturating_sub(node.last_surfaced_millis) < PRIMING_COOLDOWN_MILLIS
            {
                continue;
            }
            if node.id == self.last_surfaced {
                continue;
            }
            let better = chosen.is_none_or(|best| {
                self.nodes
                    .get(best)
                    .is_none_or(|current| node.activation > current.activation)
            });
            if better {
                chosen = Some(index);
            }
        }
        let index = chosen?;
        let node = self.nodes.get_mut(index)?;
        let activation = node.activation;
        node.activation *= 0.25;
        node.last_surfaced_millis = now_millis;
        self.wave = self.wave.saturating_add(1);
        self.last_surfaced = node.id.clone();
        Some(PrimedMemory {
            node_id: node.id.clone(),
            title: node.title.clone(),
            snippet: node.snippet.clone(),
            activation_milli: signal_milli(activation),
            wave: self.wave,
        })
    }
}

fn graph_text(node: &Node) -> String {
    let story = story_of(node);
    let tags = node.tags.join(" ");
    let links = bpc_vault::extract_links(&node.body).join(" ");
    format!("{story} {tags} {links}")
}

pub fn vault_memories(root: &Path) -> Vec<(String, String, String)> {
    bpc_vault::timeline(root, 192)
        .into_iter()
        .filter(|node| !crate::trajectory::is_state_snapshot(node))
        .filter(|node| !node.body.contains("context=autobiography"))
        .filter(|node| !node.body.contains("context=belief_revision"))
        .filter(|node| !node.body.contains("context=identity_trace"))
        .take(48)
        .map(|node| (node.id.clone(), node.title.clone(), graph_text(&node)))
        .collect()
}

#[cfg(test)]
#[path = "priming_tests.rs"]
mod tests;
