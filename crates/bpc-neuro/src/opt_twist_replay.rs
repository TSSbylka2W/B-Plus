use crate::opt_twist_hemisphere::{Decision, KNOB_COUNT, Lcg, MAX_CHOICES, OptHemisphere};
use crate::spike7d::AXES;
use std::path::{Path, PathBuf};

const MAGIC: [u8; 4] = *b"OPR1";
const MAX_ELITE: usize = 256;
const ELITE_REWARD: i64 = 200;
const BATCH: usize = 8;
const REPLAY_POLICY_LR: f32 = 0.025;
const REPLAY_VALUE_LR: f32 = 0.01;
const REPLAY_DPO_LR: f32 = 0.02;
const DECISION_BYTES: usize = KNOB_COUNT + KNOB_COUNT * MAX_CHOICES * 4 + AXES * 4;
const RECORD_BYTES: usize = 8 + 8 + DECISION_BYTES * 2;

#[derive(Clone, Debug)]
pub struct ReplayEntry {
    pub winner: Decision,
    pub loser: Decision,
    pub reward_win: i64,
    pub reward_lose: i64,
}

pub struct ReplayBuffer {
    entries: Vec<ReplayEntry>,
    pub stores: usize,
    pub updates: usize,
}

pub fn replay_path(root: &Path) -> PathBuf {
    root.join(".bpc").join("opt_replay.bin")
}

fn encode_decision(decision: &Decision, out: &mut Vec<u8>) {
    for choice in decision.choices {
        out.push(u8::try_from(choice).unwrap_or(0));
    }
    for row in &decision.probs {
        for value in row {
            out.extend_from_slice(&value.to_le_bytes());
        }
    }
    for value in &decision.callosum {
        out.extend_from_slice(&value.to_le_bytes());
    }
}

fn read_f32(bytes: &[u8], offset: &mut usize) -> Option<f32> {
    let end = offset.checked_add(4)?;
    let raw: [u8; 4] = bytes.get(*offset..end)?.try_into().ok()?;
    *offset = end;
    Some(f32::from_le_bytes(raw))
}

fn decode_decision(bytes: &[u8], offset: &mut usize) -> Option<Decision> {
    let mut choices = [0_usize; KNOB_COUNT];
    for slot in &mut choices {
        let end = offset.checked_add(1)?;
        *slot = usize::from(*bytes.get(*offset)?);
        *offset = end;
    }
    let mut probs = [[0.0_f32; MAX_CHOICES]; KNOB_COUNT];
    for row in &mut probs {
        for cell in row.iter_mut() {
            *cell = read_f32(bytes, offset)?;
        }
    }
    let mut callosum = [0.0_f32; AXES];
    for cell in &mut callosum {
        *cell = read_f32(bytes, offset)?;
    }
    Some(Decision {
        choices,
        probs,
        callosum,
        energy: [0.0_f32; AXES],
        attn: [0.0_f32; AXES],
    })
}

fn encode_entry(entry: &ReplayEntry, out: &mut Vec<u8>) {
    out.extend_from_slice(&entry.reward_win.to_le_bytes());
    out.extend_from_slice(&entry.reward_lose.to_le_bytes());
    encode_decision(&entry.winner, out);
    encode_decision(&entry.loser, out);
}

fn decode_entry(chunk: &[u8]) -> Option<ReplayEntry> {
    let win: [u8; 8] = chunk.get(..8)?.try_into().ok()?;
    let lose: [u8; 8] = chunk.get(8..16)?.try_into().ok()?;
    let mut offset = 16_usize;
    let winner = decode_decision(chunk, &mut offset)?;
    let loser = decode_decision(chunk, &mut offset)?;
    Some(ReplayEntry {
        winner,
        loser,
        reward_win: i64::from_le_bytes(win),
        reward_lose: i64::from_le_bytes(lose),
    })
}

impl ReplayBuffer {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            stores: 0,
            updates: 0,
        }
    }

    pub fn load(root: &Path) -> Self {
        let mut buffer = Self::new();
        if let Ok(bytes) = std::fs::read(replay_path(root)) {
            buffer.restore(&bytes);
        }
        buffer
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn restore(&mut self, bytes: &[u8]) {
        if bytes.get(..4) != Some(MAGIC.as_slice()) {
            return;
        }
        let mut offset = 4_usize;
        while offset + RECORD_BYTES <= bytes.len() && self.entries.len() < MAX_ELITE {
            let end = offset + RECORD_BYTES;
            let Some(chunk) = bytes.get(offset..end) else {
                break;
            };
            let Some(entry) = decode_entry(chunk) else {
                break;
            };
            self.entries.push(entry);
            offset = end;
        }
    }

    pub fn save(&self, root: &Path) {
        let path = replay_path(root);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut out = Vec::with_capacity(4 + self.entries.len() * RECORD_BYTES);
        out.extend_from_slice(&MAGIC);
        for entry in &self.entries {
            encode_entry(entry, &mut out);
        }
        let _ = std::fs::write(path, out);
    }

    pub fn record(
        &mut self,
        winner: &Decision,
        loser: &Decision,
        reward_win: i64,
        reward_lose: i64,
    ) -> bool {
        if reward_win < ELITE_REWARD || reward_win <= reward_lose {
            return false;
        }
        if self.entries.len() < MAX_ELITE {
            self.entries.push(ReplayEntry {
                winner: winner.clone(),
                loser: loser.clone(),
                reward_win,
                reward_lose,
            });
            self.stores = self.stores.saturating_add(1);
            return true;
        }
        let worst = self
            .entries
            .iter()
            .enumerate()
            .min_by_key(|(_, entry)| entry.reward_win)
            .map(|(index, entry)| (index, entry.reward_win));
        let Some((worst_index, worst_reward)) = worst else {
            return false;
        };
        if reward_win <= worst_reward {
            return false;
        }
        if let Some(slot) = self.entries.get_mut(worst_index) {
            *slot = ReplayEntry {
                winner: winner.clone(),
                loser: loser.clone(),
                reward_win,
                reward_lose,
            };
            self.stores = self.stores.saturating_add(1);
            return true;
        }
        false
    }

    pub fn distill(&mut self, hemisphere: &mut OptHemisphere, rng: &mut Lcg) -> usize {
        let count = self.entries.len();
        if count == 0 {
            return 0;
        }
        let span = u64::try_from(count).unwrap_or(1).max(1);
        let mut applied = 0_usize;
        for _ in 0..BATCH.min(count) {
            let index = usize::try_from(rng.next_u64() % span).unwrap_or(0);
            let Some(entry) = self.entries.get(index).cloned() else {
                continue;
            };
            hemisphere.dpo_update(
                &entry.winner,
                &entry.loser,
                entry.reward_win,
                entry.reward_lose,
                REPLAY_DPO_LR,
            );
            hemisphere.reward_update(&entry.winner, entry.reward_win, REPLAY_POLICY_LR);
            hemisphere.update_value(&entry.winner, entry.reward_win, REPLAY_VALUE_LR);
            applied = applied.saturating_add(1);
        }
        self.updates = self.updates.saturating_add(applied);
        applied
    }
}
