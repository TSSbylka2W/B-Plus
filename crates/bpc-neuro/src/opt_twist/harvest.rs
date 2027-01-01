use crate::opt_twist_cache::cache_path;
use crate::opt_twist_graph::GraphFeatures;
use crate::opt_twist_weights::weights_path;
use std::cell::Cell;
use std::path::{Path, PathBuf};

mod codec;

const MAGIC: [u8; 4] = *b"BHQ1";
const MAX_ENTRIES: usize = 256;
const MAX_SOURCE_BYTES: usize = 65_536;
pub const HARVEST_MIN_HITS: u64 = 100;
pub const HARVEST_VALUE_LIMIT: f32 = 0.0;
pub const KIND_FUNCTION: u8 = 0;
pub const KIND_LOOP: u8 = 1;
const SEED_MIX: u64 = 0x9e37_79b9_7f4a_7c15;
const SEED_XOR: u64 = 0x4841_5256_4553_5401;
const ASSET_WEIGHTS: &str = "opt_hemisphere.bin";
const ASSET_POLICY: &str = "opt_policy_cache.bin";

thread_local! {
    static HARVEST_FLAG: Cell<bool> = const { Cell::new(false) };
}

pub fn set_enabled(enabled: bool) {
    HARVEST_FLAG.with(|cell| cell.set(enabled));
}

pub fn flag_enabled() -> bool {
    if HARVEST_FLAG.with(|cell| cell.get()) {
        return true;
    }
    std::env::var("BPC_OPT_HARVEST")
        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
}

#[derive(Clone, Debug)]
pub struct HarvestEntry {
    pub key: u64,
    pub name: String,
    pub kind: u8,
    pub hits: u64,
    pub value: f32,
    pub archetype: usize,
    pub difficulty: usize,
    pub seed: u64,
    pub source: String,
    pub graph: GraphFeatures,
}

pub fn classify(graph: &GraphFeatures, key: u64) -> (usize, usize, u64) {
    let branches = graph.global.get(15).copied().unwrap_or(0.0);
    let vectors = graph.global.get(12).copied().unwrap_or(0.0);
    let loops = graph.global.get(4).copied().unwrap_or(0.0);
    let archetype = if vectors > 0.05 || loops > 0.5 {
        3
    } else {
        usize::from(branches > 0.1)
    };
    let difficulty = graph.nodes.len().clamp(1, 6);
    let seed = key.wrapping_mul(SEED_MIX) ^ SEED_XOR;
    (archetype, difficulty, seed)
}

impl HarvestEntry {
    pub fn new(
        key: u64,
        name: &str,
        kind: u8,
        hits: u64,
        value: f32,
        graph: &GraphFeatures,
        source: &str,
    ) -> Self {
        let (archetype, difficulty, seed) = classify(graph, key);
        Self {
            key,
            name: name.to_owned(),
            kind,
            hits,
            value,
            archetype,
            difficulty,
            seed,
            source: source.to_owned(),
            graph: graph.clone(),
        }
    }

    pub fn priority(&self) -> u64 {
        self.hits
    }
}

pub fn bounded_source(text: &str) -> String {
    if text.len() <= MAX_SOURCE_BYTES {
        return text.to_owned();
    }
    let mut end = MAX_SOURCE_BYTES;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or("").to_owned()
}

pub fn load_source(path: Option<&Path>) -> String {
    path.and_then(|item| std::fs::read_to_string(item).ok())
        .map_or_default(|text| bounded_source(&text))
}

pub struct HarvestQueue {
    entries: Vec<HarvestEntry>,
    pub pushed: usize,
}

pub fn harvest_path(root: &Path) -> PathBuf {
    root.join(".bpc").join("opt_harvest.queue")
}

impl HarvestQueue {
    pub fn load(root: &Path) -> Self {
        let entries =
            std::fs::read(harvest_path(root)).map_or_default(|data| codec::read_entries(&data));
        Self { entries, pushed: 0 }
    }

    pub fn save(&self, root: &Path) {
        let path = harvest_path(root);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, codec::write_entries(&self.entries));
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[HarvestEntry] {
        &self.entries
    }

    pub fn push(&mut self, entry: HarvestEntry) -> bool {
        if let Some(existing) = self.entries.iter_mut().find(|item| item.key == entry.key) {
            if entry.hits <= existing.hits {
                return false;
            }
            *existing = entry;
            return true;
        }
        if self.entries.len() >= MAX_ENTRIES {
            let worst = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, item)| item.priority())
                .map(|(index, item)| (index, item.priority()));
            let Some((worst_index, worst_priority)) = worst else {
                return false;
            };
            if entry.priority() <= worst_priority {
                return false;
            }
            self.entries.remove(worst_index);
        }
        self.entries.push(entry);
        self.pushed = self.pushed.saturating_add(1);
        true
    }

    pub fn pop_top(&mut self) -> Option<HarvestEntry> {
        let index = self
            .entries
            .iter()
            .enumerate()
            .max_by_key(|(_, item)| item.priority())
            .map(|(index, _)| index)?;
        Some(self.entries.remove(index))
    }
}

pub struct PushRequest<'a> {
    pub name: &'a str,
    pub kind: u8,
    pub hits: u64,
    pub key: u64,
    pub hit: bool,
    pub value: f32,
    pub graph: &'a GraphFeatures,
    pub source: &'a str,
}

pub fn maybe_push(queue: &mut HarvestQueue, request: &PushRequest<'_>) {
    if request.hits <= HARVEST_MIN_HITS {
        return;
    }
    if request.hit && request.value >= HARVEST_VALUE_LIMIT {
        return;
    }
    queue.push(HarvestEntry::new(
        request.key,
        request.name,
        request.kind,
        request.hits,
        request.value,
        request.graph,
        request.source,
    ));
}

fn copy_asset(from: &Path, to: &Path) -> bool {
    if !from.is_file() {
        return false;
    }
    if let Some(parent) = to.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::copy(from, to).is_ok()
}

pub fn auto_inject_assets(root: &Path) -> bool {
    let assets = root.join("crates").join("bpc-neuro").join("assets");
    if !assets.is_dir() {
        return false;
    }
    let weights = copy_asset(&weights_path(root), &assets.join(ASSET_WEIGHTS));
    let policy = copy_asset(&cache_path(root), &assets.join(ASSET_POLICY));
    weights && policy
}
