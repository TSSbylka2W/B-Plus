use crate::opt_twist_hemisphere::KNOB_COUNT;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAGIC: [u8; 4] = *b"OPC1";
const EMBEDDED: &[u8] = include_bytes!("../assets/opt_policy_cache.bin");
const MAX_ENTRIES: usize = 2048;
const RECORD_LEN: usize = 8 + KNOB_COUNT + 8;
const HASH_BUCKETS: f32 = 64.0;
const HASH_SEED: u64 = 0xcbf2_9ce4_8422_2325;
const HASH_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Clone, Copy, Debug)]
pub struct PolicyEntry {
    pub choices: [usize; KNOB_COUNT],
    pub reward: i64,
}

pub struct PolicyCache {
    entries: HashMap<u64, PolicyEntry>,
    pub hits: usize,
}

pub fn cache_path(root: &Path) -> PathBuf {
    root.join(".bpc").join("opt_policy_cache.bin")
}

pub fn feature_hash(features: &[f32]) -> u64 {
    let mut hash = HASH_SEED;
    for feature in features {
        let quantized = (feature.clamp(0.0, 1.0) * HASH_BUCKETS).round();
        hash ^= u64::from(quantized.to_bits());
        hash = hash.wrapping_mul(HASH_PRIME);
    }
    hash
}

fn decode_record(bytes: &[u8]) -> Option<(u64, PolicyEntry)> {
    let key_bytes: [u8; 8] = bytes.get(..8)?.try_into().ok()?;
    let key = u64::from_le_bytes(key_bytes);
    let mut choices = [0_usize; KNOB_COUNT];
    for (index, slot) in choices.iter_mut().enumerate() {
        *slot = usize::from(*bytes.get(8 + index)?);
    }
    let reward_bytes: [u8; 8] = bytes.get(8 + KNOB_COUNT..RECORD_LEN)?.try_into().ok()?;
    let reward = i64::from_le_bytes(reward_bytes);
    Some((key, PolicyEntry { choices, reward }))
}

impl PolicyCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            hits: 0,
        }
    }

    pub fn load(root: &Path) -> Self {
        let mut cache = Self::new();
        match std::fs::read(cache_path(root)) {
            Ok(bytes) => cache.restore(&bytes),
            Err(_) => cache.restore(EMBEDDED),
        }
        if cache.is_empty() {
            cache.restore(EMBEDDED);
        }
        cache
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn lookup(&mut self, key: u64) -> Option<PolicyEntry> {
        let entry = self.entries.get(&key).copied();
        if entry.is_some() {
            self.hits = self.hits.saturating_add(1);
        }
        entry
    }

    pub fn record(&mut self, key: u64, choices: [usize; KNOB_COUNT], reward: i64) -> bool {
        if let Some(entry) = self.entries.get_mut(&key) {
            if reward <= entry.reward {
                return false;
            }
            entry.reward = reward;
            entry.choices = choices;
            return true;
        }
        if self.entries.len() >= MAX_ENTRIES {
            let worst = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.reward)
                .map(|(slot, entry)| (*slot, entry.reward));
            let Some((worst_key, worst_reward)) = worst else {
                return false;
            };
            if reward <= worst_reward {
                return false;
            }
            self.entries.remove(&worst_key);
        }
        self.entries.insert(key, PolicyEntry { choices, reward });
        true
    }

    fn restore(&mut self, bytes: &[u8]) {
        if bytes.get(..4) != Some(MAGIC.as_slice()) {
            return;
        }
        let mut offset = 4_usize;
        while offset + RECORD_LEN <= bytes.len() && self.entries.len() < MAX_ENTRIES {
            let end = offset + RECORD_LEN;
            let Some(chunk) = bytes.get(offset..end) else {
                break;
            };
            let Some((key, entry)) = decode_record(chunk) else {
                break;
            };
            self.entries.insert(key, entry);
            offset = end;
        }
    }

    pub fn save(&self, root: &Path) {
        let path = cache_path(root);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut out = Vec::with_capacity(4 + self.entries.len() * RECORD_LEN);
        out.extend_from_slice(&MAGIC);
        for (key, entry) in &self.entries {
            out.extend_from_slice(&key.to_le_bytes());
            for choice in entry.choices {
                out.push(u8::try_from(choice).unwrap_or(0));
            }
            out.extend_from_slice(&entry.reward.to_le_bytes());
        }
        let _ = std::fs::write(path, out);
    }
}
