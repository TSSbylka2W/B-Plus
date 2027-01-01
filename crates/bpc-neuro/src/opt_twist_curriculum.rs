use crate::opt_twist_hemisphere::Lcg;
use crate::opt_twist_synth::ARCHETYPES;
use std::path::{Path, PathBuf};

const MAGIC: [u8; 4] = *b"OCU1";
const MAX_WEIGHT: f32 = 4.0;
const MIN_WEIGHT: f32 = 0.25;
const WEAK_MARGIN: i64 = 25;
const WEAK_GAIN: f32 = 0.35;
const MAX_DIFFICULTY: usize = 3;
const STREAK_STEP: usize = 3;
const RECORD_LEN: usize = 4 + ARCHETYPES * 4 * 3;

#[derive(Clone, Debug)]
pub struct Curriculum {
    weights: [f32; ARCHETYPES],
    difficulty: [usize; ARCHETYPES],
    streak: [usize; ARCHETYPES],
    pub updates: usize,
}

pub fn curriculum_path(root: &Path) -> PathBuf {
    root.join(".bpc").join("opt_curriculum.bin")
}

fn read_u32(chunks: &mut std::slice::Iter<'_, [u8; 4]>) -> Option<u32> {
    let chunk = chunks.next()?;
    Some(u32::from_le_bytes(*chunk))
}

impl Curriculum {
    pub fn seeded() -> Self {
        Self {
            weights: [1.0_f32; ARCHETYPES],
            difficulty: [0_usize; ARCHETYPES],
            streak: [0_usize; ARCHETYPES],
            updates: 0,
        }
    }

    pub fn load(root: &Path) -> Self {
        if let Ok(bytes) = std::fs::read(curriculum_path(root))
            && let Some(curriculum) = Self::decode(&bytes)
        {
            return curriculum;
        }
        Self::seeded()
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.get(..4) != Some(MAGIC.as_slice()) {
            return None;
        }
        let payload = bytes.get(4..)?;
        if payload.len() != RECORD_LEN - 4 {
            return None;
        }
        let (chunk_slice, _) = payload.as_chunks::<4>();
        let mut chunks = chunk_slice.iter();
        let mut curriculum = Self::seeded();
        for slot in &mut curriculum.weights {
            let raw = read_u32(&mut chunks)?;
            let value = f32::from_bits(raw);
            *slot = if value.is_finite() {
                value.clamp(MIN_WEIGHT, MAX_WEIGHT)
            } else {
                1.0
            };
        }
        for slot in &mut curriculum.difficulty {
            let raw = read_u32(&mut chunks)?;
            *slot = usize::try_from(raw).unwrap_or(0).min(MAX_DIFFICULTY);
        }
        for slot in &mut curriculum.streak {
            let raw = read_u32(&mut chunks)?;
            *slot = usize::try_from(raw).unwrap_or(0).min(usize::MAX / 2);
        }
        Some(curriculum)
    }

    pub fn save(&self, root: &Path) {
        let path = curriculum_path(root);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut out = Vec::with_capacity(RECORD_LEN);
        out.extend_from_slice(&MAGIC);
        for weight in self.weights {
            out.extend_from_slice(&weight.to_le_bytes());
        }
        for level in self.difficulty {
            let raw = u32::try_from(level).unwrap_or(0);
            out.extend_from_slice(&raw.to_le_bytes());
        }
        for streak in self.streak {
            let raw = u32::try_from(streak).unwrap_or(u32::MAX);
            out.extend_from_slice(&raw.to_le_bytes());
        }
        let _ = std::fs::write(path, out);
    }

    pub fn choose(&self, cycle: usize) -> (usize, usize, u64) {
        let seed = 0x4355_5252_4943_0001_u64
            ^ u64::try_from(cycle)
                .unwrap_or(0)
                .wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut rng = Lcg::new(seed);
        let total = self.weights.iter().sum::<f32>().max(0.001);
        let target = rng.unit() * total;
        let mut accumulator = 0.0_f32;
        let mut chosen = 0_usize;
        for (index, weight) in self.weights.iter().enumerate() {
            accumulator += *weight;
            if target <= accumulator {
                chosen = index;
                break;
            }
        }
        let bits = rng.next_u64();
        let level = self.difficulty.get(chosen).copied().unwrap_or(0);
        (chosen, level, bits)
    }

    pub fn observe(
        &mut self,
        archetype: usize,
        best_reward: i64,
        anchor_reward: i64,
        duel_lost: bool,
    ) {
        let weak = best_reward <= anchor_reward.saturating_add(WEAK_MARGIN) || duel_lost;
        if let Some(weight) = self.weights.get_mut(archetype) {
            if weak {
                *weight = (*weight + WEAK_GAIN).min(MAX_WEIGHT);
            } else {
                *weight = (*weight * 0.9).max(MIN_WEIGHT);
            }
        }
        if let Some(streak) = self.streak.get_mut(archetype) {
            if weak {
                *streak = streak.saturating_add(1);
                if *streak % STREAK_STEP == 0
                    && let Some(level) = self.difficulty.get_mut(archetype)
                {
                    *level = level.saturating_add(1).min(MAX_DIFFICULTY);
                }
            } else {
                *streak = 0;
            }
        }
        self.updates = self.updates.saturating_add(1);
    }

    pub fn weights(&self) -> [f32; ARCHETYPES] {
        self.weights
    }

    pub fn difficulty(&self) -> [usize; ARCHETYPES] {
        self.difficulty
    }
}
