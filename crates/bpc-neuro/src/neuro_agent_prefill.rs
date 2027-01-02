use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent::{AgentMeta, AgentTask};
use crate::neuro_agent_origin::{SourceOrigin, TaggedSource};
use crate::neuro_agent_prepare::GenerationRequest;
use crate::neuro_agent_react::setup_react;
use crate::neuro_agent_setup_cache::ReactSetup;
use crate::verify_pool_types::Reward;
use rayon::prelude::*;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

pub struct Prepared {
    pub backend: String,
    pub sources: Vec<TaggedSource>,
    pub checked: Vec<Reward>,
    pub repaired_before: usize,
    pub repaired_inline: bool,
    pub trace: Vec<String>,
}

struct SetupItem {
    task: AgentTask,
    setup: ReactSetup,
    name: String,
}

fn prepared_cache() -> &'static Mutex<HashMap<u64, Prepared>> {
    static CACHE: OnceLock<Mutex<HashMap<u64, Prepared>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn prepared_key(task: &AgentTask, iteration: usize, feedback: &str, vault: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    task.language.label().hash(&mut hasher);
    task.target_file.hash(&mut hasher);
    task.signature.hash(&mut hasher);
    task.seed.hash(&mut hasher);
    task.batch.hash(&mut hasher);
    iteration.hash(&mut hasher);
    feedback.hash(&mut hasher);
    vault.hash(&mut hasher);
    hasher.finish()
}

pub fn take_prepared(key: u64) -> Option<Prepared> {
    let mut guard = prepared_cache().lock().ok()?;
    guard.remove(&key)
}

fn setup_items(root: &Path, brain: &BrainModel, tasks: &[(String, AgentTask)]) -> Vec<SetupItem> {
    let trace = crate::neuro_agent_origin::bench_trace();
    tasks
        .par_iter()
        .map(|(name, task)| {
            let task_root = root.join(name);
            let _ = fs::create_dir_all(task_root.join(".bpc"));
            let started = Instant::now();
            let setup = setup_react(&task_root, task, brain);
            if trace {
                eprintln!("timing setup_task name={} ms={}", name, started.elapsed().as_millis());
            }
            SetupItem { task: task.clone(), setup, name: name.clone() }
        })
        .collect()
}

fn decode_request(item: &SetupItem) -> crate::neuro_agent_snn::DecodeRequest<'_> {
    crate::neuro_agent_snn::DecodeRequest {
        language: item.task.language,
        signature: &item.task.signature,
        task: item.task.task.as_deref().unwrap_or(""),
        feedback: "",
        vault_context: &item.setup.vault_text,
    }
}

fn task_salt(task: &AgentTask) -> usize {
    usize::try_from(task.seed).unwrap_or(0)
}

fn needs_decode(task: &AgentTask) -> bool {
    task.seed_source
        .as_deref()
        .is_none_or(|seed| seed.trim().is_empty())
}

fn decode_width(task: &AgentTask, gpu: bool) -> usize {
    if task.batch == crate::batch_width::FAST_BATCH {
        crate::batch_width::fast_pass_width(task.batch, gpu)
    } else {
        crate::batch_width::width(task.batch, gpu)
    }
}

fn prefill_decoded(brain: &BrainModel, tokenizer: &CodeTokenizer, items: &[SetupItem]) {
    let attention = items.iter().find_map(|item| item.setup.attention);
    let gpu = crate::batch_width::gpu_ready(
        attention.is_some(),
        brain.shape.layers,
        brain.shape.neurons,
        tokenizer.len(),
    );
    let mut slots: Vec<usize> = Vec::new();
    let mut requests: Vec<crate::neuro_agent_snn::DecodeRequest<'_>> = Vec::new();
    let mut widths: Vec<usize> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if !needs_decode(&item.task) {
            continue;
        }
        slots.push(index);
        requests.push(decode_request(item));
        widths.push(decode_width(&item.task, gpu));
    }
    if slots.is_empty() {
        return;
    }
    let multi_items: Vec<crate::neuro_agent_snn::MultiItem<'_>> = requests
        .iter()
        .zip(widths.iter())
        .zip(slots.iter())
        .map(
            |((request, &width), &index)| crate::neuro_agent_snn::MultiItem {
                request,
                batch: width,
                salt: items.get(index).map_or(0, |item| task_salt(&item.task)),
                scale: items.get(index).map_or(1000, |item| {
                    crate::neuro_agent_setup_cache::focus_scale(&item.task)
                }),
            },
        )
        .collect();
    let results = crate::neuro_agent_snn::decode_many(attention, brain, tokenizer, &multi_items);
    for (position, result) in results.into_iter().enumerate() {
        let Some((request, &width)) = requests.get(position).zip(widths.get(position)) else {
            continue;
        };
        let Some(&index) = slots.get(position) else {
            continue;
        };
        let Some(item) = items.get(index) else {
            continue;
        };
        let salt = task_salt(&item.task);
        let key = crate::neuro_agent_setup_cache::decode_key(request, width, salt);
        crate::neuro_agent_setup_cache::store_decoded(key, result);
    }
}

fn prepare_one(item: &SetupItem, brain: &BrainModel) -> (u64, Prepared) {
    let trace = crate::neuro_agent_origin::bench_trace();
    let phase = Instant::now();
    let mut meta = AgentMeta::default();
    let generation = GenerationRequest {
        task: &item.task,
        plan: &item.setup.plan,
        brain,
        tokenizer: &item.setup.tokenizer,
        attention: item.setup.attention,
        vault: &item.setup.vault_text,
        helpers: &item.setup.helper_source,
        pipeline: &item.setup.pipeline,
        edit_base: item.setup.edit_base.as_deref(),
    };
    let (backend, mut sources, repaired_before) = crate::neuro_agent_prepare::prepare_sources(
        &generation,
        "",
        &[],
        None,
        SourceOrigin::Ir,
        0,
        &mut meta,
    );
    let prep_ms = phase.elapsed().as_millis();
    let repair_start = Instant::now();
    let (checked, repaired_inline) =
        crate::neuro_agent_oracle_flow::prepare_repair_and_verify(
            &item.task,
            &item.setup.plan,
            &mut sources,
        );
    if trace {
        eprintln!(
            "timing prepare name={} prep_ms={} repair_ms={} sources={}",
            item.name,
            prep_ms,
            repair_start.elapsed().as_millis(),
            sources.len()
        );
    }
    let key = prepared_key(&item.task, 0, "", &item.setup.vault_text);
    (
        key,
        Prepared {
            backend,
            sources,
            checked,
            repaired_before,
            repaired_inline,
            trace: meta.trace,
        },
    )
}

pub fn prefill_round(
    root: &Path,
    brain: &BrainModel,
    tokenizer: &CodeTokenizer,
    tasks: &[(String, AgentTask)],
) {
    if tasks.is_empty() {
        return;
    }
    let trace = crate::neuro_agent_origin::bench_trace();
    let setup_start = Instant::now();
    let items = setup_items(root, brain, tasks);
    let setup_ms = setup_start.elapsed().as_millis();
    let decode_start = Instant::now();
    prefill_decoded(brain, tokenizer, &items);
    let decode_ms = decode_start.elapsed().as_millis();
    let prepare_start = Instant::now();
    let prepared: Vec<(u64, Prepared)> = (0..items.len())
        .into_par_iter()
        .filter_map(|index| items.get(index).map(|item| prepare_one(item, brain)))
        .collect();
    let prepare_ms = prepare_start.elapsed().as_millis();
    let Ok(mut guard) = prepared_cache().lock() else {
        return;
    };
    if guard.len() >= 512 {
        guard.clear();
    }
    for (key, value) in prepared {
        guard.insert(key, value);
    }
    if trace {
        eprintln!(
            "timing prefill tasks={} setup_ms={} decode_ms={} prepare_ms={}",
            items.len(),
            setup_ms,
            decode_ms,
            prepare_ms
        );
    }
}
