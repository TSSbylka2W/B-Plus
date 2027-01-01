use crate::dmn::{SpontaneousKind, SpontaneousThought};
use bpc_vault::Node;

const POSITIVE_MARKERS: &[&str] = &[
    "получилось",
    "победа",
    "радость",
    "спокойно",
    "хорошо",
    "легче",
    "удалось",
    "great",
    "win",
];

const NEGATIVE_MARKERS: &[&str] = &[
    "устал",
    "тяжело",
    "плохо",
    "ошибка",
    "сломал",
    "не работает",
    "больно",
    "груст",
    "tired",
    "fail",
];

const STOP_TERMS: &[&str] = &[
    "это",
    "как",
    "что",
    "было",
    "стало",
    "тебя",
    "меня",
    "теперь",
    "раньше",
    "context",
    "story",
    "time",
    "valence",
    "energy",
    "salience",
];

fn text_polarity(text: &str) -> f32 {
    let lower = text.to_lowercase();
    if let Some(index) = lower.find("valence=") {
        let tail = &lower[index + 8..];
        if let Some(token) = tail.split_whitespace().next()
            && let Ok(value) = token.parse::<f32>()
        {
            return value.clamp(-1.0, 1.0);
        }
    }
    let mut score = 0.0_f32;
    for marker in POSITIVE_MARKERS {
        if lower.contains(marker) {
            score += 0.35;
        }
    }
    for marker in NEGATIVE_MARKERS {
        if lower.contains(marker) {
            score -= 0.35;
        }
    }
    score.clamp(-1.0, 1.0)
}

fn terms(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut out = Vec::new();
    for raw in lower.split(|ch: char| !ch.is_alphanumeric()) {
        if raw.chars().count() < 4 || STOP_TERMS.contains(&raw) {
            continue;
        }
        if !out.iter().any(|known| known == raw) {
            out.push(raw.to_owned());
        }
    }
    out
}

fn shared_terms(left: &Node, right: &Node) -> usize {
    let left_terms = terms(&format!("{} {}", left.title, left.body));
    let right_terms = terms(&format!("{} {}", right.title, right.body));
    left_terms
        .iter()
        .filter(|term| right_terms.iter().any(|other| other == *term))
        .count()
}

fn snippet(node: &Node) -> String {
    let story = node
        .body
        .split("story=")
        .nth(1)
        .unwrap_or(node.body.as_str());
    story.trim().chars().take(64).collect()
}

fn contradiction_thought(
    older: &Node,
    newer: &Node,
    shared: usize,
    delta: f32,
) -> SpontaneousThought {
    let shared_boost = f32::from(u16::try_from(shared.min(4)).unwrap_or(0)).mul_add(0.08, 0.55);
    let confidence = delta.mul_add(0.25, shared_boost).clamp(0.0, 1.0);
    let text = format!(
        "Противоречие в памяти: раньше «{}», теперь «{}». Что из этого верно сейчас?",
        snippet(older),
        snippet(newer)
    );
    SpontaneousThought {
        kind: SpontaneousKind::Contradiction,
        resonance: confidence,
        noise: 0.5,
        urgency: confidence,
        memory_id: newer.id.clone(),
        text,
    }
}

pub fn scan_contradictions(nodes: &[Node]) -> Option<SpontaneousThought> {
    let mut best: Option<(f32, SpontaneousThought)> = None;
    for (index, left) in nodes.iter().enumerate() {
        for right in nodes.iter().skip(index + 1) {
            let left_polarity = text_polarity(&left.body);
            let right_polarity = text_polarity(&right.body);
            let delta = (left_polarity - right_polarity).abs();
            if delta < 0.25 || (left_polarity * right_polarity) >= 0.0 {
                continue;
            }
            let shared = shared_terms(left, right);
            if shared == 0 {
                continue;
            }
            let (older, newer) = if left.stamp <= right.stamp {
                (left, right)
            } else {
                (right, left)
            };
            let thought = contradiction_thought(older, newer, shared, delta);
            let better = best
                .as_ref()
                .is_none_or(|(score, _)| thought.urgency > *score);
            if better {
                best = Some((thought.urgency, thought));
            }
        }
    }
    best.map(|(_, thought)| thought)
}
