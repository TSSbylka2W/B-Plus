use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent::{AgentMeta, AgentTask};
use crate::neuro_agent_plan::TaskPlan;
use crate::spiking_attention::SpikingAttention;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

pub struct ReactSetup {
    pub tokenizer: CodeTokenizer,
    pub attention: Option<&'static SpikingAttention>,
    pub meta: AgentMeta,
    pub plan: TaskPlan,
    pub vault_text: String,
    pub helper_source: String,
    pub pipeline: String,
    pub edit_base: Option<String>,
}

#[derive(Clone)]
pub struct CachedSetup {
    pub meta: AgentMeta,
    pub plan: TaskPlan,
    pub vault_text: String,
    pub helper_source: String,
    pub pipeline: String,
    pub edit_base: Option<String>,
}

fn cache() -> &'static Mutex<HashMap<String, CachedSetup>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedSetup>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn setup_key(root: &Path, task: &AgentTask) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{:?}|{:?}|{:?}|{:?}",
        root.to_string_lossy(),
        task.language.label(),
        task.target_file,
        task.signature,
        task.task.as_deref().unwrap_or(""),
        task.test.as_deref().unwrap_or(""),
        task.quality,
        task.edit_mode,
        task.patch_start,
        task.patch_end
    )
}

pub fn get(key: &str) -> Option<CachedSetup> {
    let guard = cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.get(key).cloned()
}

pub fn store(key: String, value: CachedSetup) {
    let mut guard = cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.len() >= 4096 {
        guard.clear();
    }
    guard.insert(key, value);
}

fn token_cache() -> &'static Mutex<HashMap<u64, Vec<u32>>> {
    static CACHE: OnceLock<Mutex<HashMap<u64, Vec<u32>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn prefix_tokens(text: &str, tokenizer: &CodeTokenizer, limit: usize) -> Vec<u32> {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    tokenizer.len().hash(&mut hasher);
    let key = hasher.finish();
    if let Ok(guard) = token_cache().lock()
        && let Some(hit) = guard.get(&key)
    {
        return hit.clone();
    }
    let mut tokens = tokenizer.encode(text);
    tokens.truncate(limit);
    if let Ok(mut guard) = token_cache().lock() {
        if guard.len() >= 512 {
            guard.clear();
        }
        guard.insert(key, tokens.clone());
    }
    tokens
}

fn events_cache() -> &'static Mutex<HashMap<u64, Vec<u32>>> {
    static CACHE: OnceLock<Mutex<HashMap<u64, Vec<u32>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn cached_events(key_text: &str, limit: usize, build: impl FnOnce() -> Vec<u32>) -> Vec<u32> {
    let mut hasher = DefaultHasher::new();
    key_text.hash(&mut hasher);
    limit.hash(&mut hasher);
    let key = hasher.finish();
    if let Ok(guard) = events_cache().lock()
        && let Some(hit) = guard.get(&key)
    {
        return hit.clone();
    }
    let mut events = build();
    events.truncate(limit);
    if let Ok(mut guard) = events_cache().lock() {
        if guard.len() >= 512 {
            guard.clear();
        }
        guard.insert(key, events.clone());
    }
    events
}

type DecodedCache = Mutex<HashMap<u64, (String, Vec<String>)>>;

fn decoded_cache() -> &'static DecodedCache {
    static CACHE: OnceLock<DecodedCache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn decode_key(
    request: &crate::neuro_agent_snn::DecodeRequest<'_>,
    batch: usize,
    salt: usize,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    request.language.label().hash(&mut hasher);
    request.signature.hash(&mut hasher);
    request.task.hash(&mut hasher);
    request.feedback.hash(&mut hasher);
    request.vault_context.hash(&mut hasher);
    batch.hash(&mut hasher);
    salt.hash(&mut hasher);
    hasher.finish()
}

pub fn take_decoded(key: u64) -> Option<(String, Vec<String>)> {
    let mut guard = decoded_cache().lock().ok()?;
    guard.remove(&key)
}

pub fn store_decoded(key: u64, value: (String, Vec<String>)) {
    let Ok(mut guard) = decoded_cache().lock() else {
        return;
    };
    if guard.len() >= 512 {
        guard.clear();
    }
    guard.insert(key, value);
}

#[derive(Clone, Copy)]
struct FocusState {
    visit: u64,
    observed: u64,
    last: i32,
    repeats: u32,
}

type FocusCache = Mutex<HashMap<u64, FocusState>>;

fn focus_cache() -> &'static FocusCache {
    static CACHE: OnceLock<FocusCache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn focus_key(task: &AgentTask) -> u64 {
    let mut hasher = DefaultHasher::new();
    task.language.label().hash(&mut hasher);
    task.target_file.hash(&mut hasher);
    task.signature.hash(&mut hasher);
    task.task.as_deref().unwrap_or("").hash(&mut hasher);
    task.seed.hash(&mut hasher);
    hasher.finish()
}

fn focus_scale_of(repeats: u32) -> i64 {
    match repeats {
        0 => 1000,
        1 => 1500,
        _ => 2000,
    }
}

pub fn focus_scale(task: &AgentTask) -> i64 {
    let key = focus_key(task);
    let repeats = match focus_cache().lock() {
        Ok(guard) => guard.get(&key).map_or(0, |state| state.repeats),
        Err(_) => 0,
    };
    focus_scale_of(repeats)
}

pub fn focus_begin(task: &AgentTask) {
    let key = focus_key(task);
    let repeats = match focus_cache().lock() {
        Ok(mut guard) => {
            let entry = guard.entry(key).or_insert(FocusState {
                visit: 0,
                observed: 0,
                last: i32::MIN,
                repeats: 0,
            });
            entry.visit = entry.visit.saturating_add(1);
            entry.repeats
        }
        Err(_) => 0,
    };
    crate::neuro_agent_snn::set_exploration_scale(focus_scale_of(repeats));
}

pub fn focus_observe(task: &AgentTask, mean_reward: i32) {
    let key = focus_key(task);
    let Ok(mut guard) = focus_cache().lock() else {
        return;
    };
    let entry = guard.entry(key).or_insert(FocusState {
        visit: 0,
        observed: 0,
        last: i32::MIN,
        repeats: 0,
    });
    if entry.observed != entry.visit {
        if entry.last == mean_reward {
            entry.repeats = entry.repeats.saturating_add(1);
        } else {
            entry.repeats = 0;
        }
        entry.last = mean_reward;
        entry.observed = entry.visit;
    } else if entry.repeats == 0 {
        entry.last = mean_reward;
    }
}

pub fn focus_success(task: &AgentTask) {
    if let Ok(mut guard) = focus_cache().lock() {
        guard.remove(&focus_key(task));
    }
    crate::neuro_agent_snn::set_exploration_scale(1000);
}

pub fn assemble(
    cached: CachedSetup,
    tokenizer: CodeTokenizer,
    attention: Option<&'static SpikingAttention>,
) -> ReactSetup {
    ReactSetup {
        tokenizer,
        attention,
        meta: cached.meta,
        plan: cached.plan,
        vault_text: cached.vault_text,
        helper_source: cached.helper_source,
        pipeline: cached.pipeline,
        edit_base: cached.edit_base,
    }
}
