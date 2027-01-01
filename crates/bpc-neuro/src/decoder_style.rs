use crate::neuromod::NeuromodulatorState;
use std::collections::VecDeque;

pub const ROBOT_CLICHES: &[&str] = &[
    "чем могу помочь",
    "как я могу",
    "чем я могу",
    "пожалуйста",
    "обращайтесь",
    "если нужна помощь",
    "рад видеть",
    "готов к работе",
    "всегда готов",
    "с удовольствием помогу",
    "всегда рад",
    "надеюсь это поможет",
];

pub const RECENT_REPLY_LIMIT: usize = 20;
const DEFAULT_CLICHE_PENALTY: f32 = 8.0;
const DEFAULT_REPETITION_PENALTY: f32 = 1.35;

#[derive(Clone, Debug)]
pub struct VoiceDecoder {
    recent_replies: VecDeque<String>,
    banned_ids: Vec<usize>,
    cliche_penalty: f32,
    repetition_penalty: f32,
}

impl Default for VoiceDecoder {
    fn default() -> Self {
        Self::new(&[])
    }
}

impl VoiceDecoder {
    pub fn new(vocabulary: &[String]) -> Self {
        let banned_ids = vocabulary
            .iter()
            .enumerate()
            .filter_map(|(index, token)| {
                let lower = token.to_lowercase();
                ROBOT_CLICHES
                    .iter()
                    .any(|cliche| lower.contains(cliche))
                    .then_some(index)
            })
            .collect();
        Self {
            recent_replies: VecDeque::new(),
            banned_ids,
            cliche_penalty: DEFAULT_CLICHE_PENALTY,
            repetition_penalty: DEFAULT_REPETITION_PENALTY,
        }
    }

    pub fn with_penalties(
        vocabulary: &[String],
        cliche_penalty: f32,
        repetition_penalty: f32,
    ) -> Self {
        let mut decoder = Self::new(vocabulary);
        decoder.cliche_penalty = cliche_penalty.max(0.0);
        decoder.repetition_penalty = repetition_penalty.max(1.0);
        decoder
    }

    pub fn temperature(&self, neuromod: &NeuromodulatorState, human_context: f32) -> f32 {
        let context = human_context.clamp(0.0, 1.0);
        let rise = neuromod
            .arousal
            .mul_add(0.12, neuromod.dopamine.mul_add(0.08, 0.85));
        let contextual = context.mul_add(0.05, rise);
        let settled = (neuromod.serotonin - 0.6)
            .max(0.0)
            .mul_add(-0.05, contextual);
        let pain = if neuromod.is_pain() { 0.12 } else { 0.0 };
        (settled - pain).clamp(0.85, 1.15)
    }

    pub fn dynamic_temperature(&self, neuromod: &NeuromodulatorState, human_context: f32) -> f32 {
        self.temperature(neuromod, human_context)
    }

    pub fn remember_reply(&mut self, reply: &str) {
        let normalized = reply.trim().to_lowercase();
        if normalized.is_empty() {
            return;
        }
        self.recent_replies.push_back(normalized);
        while self.recent_replies.len() > RECENT_REPLY_LIMIT {
            self.recent_replies.pop_front();
        }
    }

    pub fn recent_reply_count(&self) -> usize {
        self.recent_replies.len()
    }

    pub fn is_cliche(&self, text: &str) -> bool {
        let lower = text.to_lowercase();
        if ROBOT_CLICHES.iter().any(|cliche| lower.contains(cliche)) {
            return true;
        }
        self.recent_replies.iter().any(|reply| reply == &lower)
    }

    pub fn penalize_logits(&self, logits: &mut [f32], recent_tokens: &[u32]) -> usize {
        let mut touched = 0_usize;
        for &index in &self.banned_ids {
            if let Some(logit) = logits.get_mut(index) {
                *logit -= self.cliche_penalty;
                touched = touched.saturating_add(1);
            }
        }
        for &token in recent_tokens {
            let Ok(index) = usize::try_from(token) else {
                continue;
            };
            if let Some(logit) = logits.get_mut(index) {
                *logit = if *logit > 0.0 {
                    *logit / self.repetition_penalty
                } else {
                    *logit * self.repetition_penalty
                };
                touched = touched.saturating_add(1);
            }
        }
        touched
    }

    pub fn penalize_vocab_logits(
        &self,
        logits: &mut [f32],
        vocabulary: &[String],
        recent_tokens: &[u32],
    ) -> usize {
        let mut touched = self.penalize_logits(logits, recent_tokens);
        let reply_penalty = self.cliche_penalty * 0.35;
        for (index, token) in vocabulary.iter().enumerate() {
            let lower = token.to_lowercase();
            if lower.chars().count() < 3 || self.banned_ids.contains(&index) {
                continue;
            }
            let repeated = self
                .recent_replies
                .iter()
                .any(|reply| reply.contains(&lower));
            if repeated && let Some(logit) = logits.get_mut(index) {
                *logit -= reply_penalty;
                touched = touched.saturating_add(1);
            }
        }
        touched
    }
}
