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
