use crate::neuro_agent::AgentTask;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};

struct EliteEntry {
    source: String,
    reward: i32,
}

type EliteCache = Mutex<HashMap<u64, EliteEntry>>;

fn elite_cache() -> &'static EliteCache {
    static CACHE: OnceLock<EliteCache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn elite_key(task: &AgentTask) -> u64 {
    let mut hasher = DefaultHasher::new();
    task.language.label().hash(&mut hasher);
    task.target_file.hash(&mut hasher);
    task.signature.hash(&mut hasher);
    task.task.as_deref().unwrap_or("").hash(&mut hasher);
    task.seed.hash(&mut hasher);
    hasher.finish()
}

pub fn elite_finish(task: &AgentTask, samples: &mut Vec<(i32, String)>) {
    let cap = if task.language == crate::verify_pool_types::CodeLanguage::Rust {
        crate::grpo::GROUP_SIZE
    } else {
        crate::grpo::BPLUS_GROUP_SIZE
    };
    samples.truncate(cap);
    if let Some((reward, source)) = samples.first() {
        elite_offer(task, source, *reward);
    }
}

pub fn elite_offer(task: &AgentTask, source: &str, reward: i32) {
    if source.trim().is_empty() {
        return;
    }
    let Ok(mut guard) = elite_cache().lock() else {
        return;
    };
    let key = elite_key(task);
    let replace = guard.get(&key).is_none_or(|entry| reward > entry.reward);
    if replace {
        guard.insert(
            key,
            EliteEntry {
                source: source.to_owned(),
                reward,
            },
        );
    }
}

pub fn elite_merge(task: &AgentTask, samples: &mut Vec<(i32, String)>) {
    let key = elite_key(task);
    let best = elite_cache().lock().ok().and_then(|guard| {
        guard
            .get(&key)
            .map(|entry| (entry.reward, entry.source.clone()))
    });
    let Some((reward, source)) = best else {
        return;
    };
    if samples.iter().any(|(_, existing)| existing == &source) {
        return;
    }
    samples.push((reward, source));
}
