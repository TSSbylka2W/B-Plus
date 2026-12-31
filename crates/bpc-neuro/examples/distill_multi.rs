use bpc_neuro::brain_distill::{
    DistillConfig, DistillExample, encode_example, train_teacher_forced,
};
use bpc_neuro::brain_model::BrainModel;
use bpc_neuro::code_tokenizer::CodeTokenizer;
use bpc_neuro::distill_data::{collect_distill_tasks, prompt_for, prompt_text, teacher_source};
use bpc_neuro::neuro_agent::AgentTask;
use bpc_neuro::verify_pool::CodeLanguage;
use std::path::Path;
use std::time::Instant;

const SEED: u64 = 0x0011_5eed_1234_abcd;
const LIMIT: usize = 300;
const EPOCHS: usize = 20;

fn category(task: &AgentTask) -> &'static str {
    if task.signature.contains("struct ") {
        "struct_impl"
    } else if task.signature.contains("&'a mut [u8]") {
        "mut_slice"
    } else if task.signature.contains("chunks: &[&[u8]]") {
        "stream"
    } else if task.signature.contains("<'a>") {
        "lifetime"
    } else if task
        .task
        .as_deref()
        .is_some_and(|spec| spec.contains("AtomicUsize"))
    {
        "atomic"
    } else {
        "other"
    }
}

fn bump(counts: &mut Vec<(&'static str, usize)>, kind: &'static str) {
    match counts.iter_mut().find(|(name, _)| *name == kind) {
        Some((_, count)) => *count += 1,
        None => counts.push((kind, 1)),
    }
}

fn build_with_stats(
    tokenizer: &CodeTokenizer,
    tasks: &[AgentTask],
) -> (Vec<DistillExample>, Vec<(&'static str, usize)>, usize) {
    let mut examples = Vec::new();
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    let mut tokens = 0_usize;
    for task in tasks {
        if examples.len() >= LIMIT {
            break;
        }
        let Some(source) = teacher_source(task) else {
            continue;
        };
        let prompt = prompt_text(task);
        let Some(example) = encode_example(tokenizer, &prompt, &source) else {
            continue;
        };
        bump(&mut counts, category(task));
        tokens = tokens.saturating_add(example.response.len());
        examples.push(example);
    }
    (examples, counts, tokens)
}

fn raw_const(source: &str, marker: &str) -> Option<String> {
    let start = source.find(marker)?.saturating_add(marker.len());
    let rest = source.get(start..)?;
    let end = rest.find('"')?;
    rest.get(..end).map(str::to_owned)
}

fn bplus_parts(name: &str) -> Option<(String, String)> {
    let fn_name = match name {
        "frame" => format!("frame_parse_{SEED:016x}"),
        "swar" => format!("swar_dispatch_{SEED:016x}"),
        "ring" => format!("ring_state_{SEED:016x}"),
        "fsm" => format!("fsm_step_{SEED:016x}"),
        "limits" => format!("limits_eval_{SEED:016x}"),
        "modinv" => format!("mod_solve_{SEED:016x}"),
        _ => return None,
    };
    let signature = match name {
        "frame" => format!("fn {fn_name}(header: i64, payload: i64) -> i64"),
        "swar" => format!("fn {fn_name}(bytes: i64, selector: i64, nth: i64) -> i64"),
        "ring" => {
            format!("fn {fn_name}(cap: Global, capacity: i64, op: i64, value: i64) -> i64")
        }
        "fsm" => format!("fn {fn_name}(current: i64, signal: i64) -> i64"),
        "limits" => format!("fn {fn_name}(base: i64, factor: i64, limit: i64) -> i64"),
        "modinv" => format!("fn {fn_name}(value: i64, divisor: i64, modulus: i64) -> i64"),
        _ => return None,
    };
    Some((fn_name, signature))
}

fn hard_bplus_examples(tokenizer: &CodeTokenizer) -> Vec<DistillExample> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("bplus");
    let mut examples = Vec::new();
    for name in ["frame", "swar", "ring", "fsm", "limits", "modinv"] {
        let path = base.join(format!("{name}.rs"));
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(reference) = raw_const(&text, "const REFERENCE: &str = r\"") else {
            continue;
        };
        let Some(spec) = raw_const(&text, "const SPEC: &str = \"") else {
            continue;
        };
        let Some((fn_name, signature)) = bplus_parts(name) else {
            continue;
        };
        let source = reference.replace("__FN__", &fn_name);
        let prompt = prompt_for(CodeLanguage::BPlus, &signature, &spec);
        if let Some(example) = encode_example(tokenizer, &prompt, &source) {
            examples.push(example);
        }
    }
    examples
}

fn main() -> Result<(), String> {
    let tokenizer = CodeTokenizer::seeded();
    let started = Instant::now();
    let tasks = collect_distill_tasks(SEED, LIMIT);
    let (mut examples, mut counts, mut response_tokens) = build_with_stats(&tokenizer, &tasks);
    let bplus = hard_bplus_examples(&tokenizer);
    for example in &bplus {
        response_tokens = response_tokens.saturating_add(example.response.len());
    }
    if !bplus.is_empty() {
        bump(&mut counts, "hard_bplus");
    }
    examples.extend(bplus);
    let summary: Vec<String> = counts
        .iter()
        .map(|(name, count)| format!("{name}={count}"))
        .collect();
    println!(
        "dataset examples={} response_tokens={} build_ms={} mix={}",
        examples.len(),
        response_tokens,
        started.elapsed().as_millis(),
        summary.join(",")
    );
    let root = Path::new("C:/B-Plus");
    let mut brain = BrainModel::load_for_root(root).map_err(|error| error.to_string())?;
    let config = DistillConfig {
        epochs: EPOCHS,
        ..DistillConfig::default()
    };
    let train_started = Instant::now();
    let report = train_teacher_forced(&mut brain, &tokenizer, &examples, &config);
    println!(
        "distill examples={} epochs={} targets={} correct_before={} correct_after={} loss_before_milli={} loss_after_milli={} updates={} ops={} backend={} elapsed_ms={}",
        report.examples,
        report.epochs,
        report.targets,
        report.correct_before,
        report.correct_after,
        report.loss_before_milli,
        report.loss_after_milli,
        report.updates,
        report.ops,
        report.backend,
        train_started.elapsed().as_millis()
    );
    brain.save_for_root(root).map_err(|error| error.to_string())?;
    println!(
        "saved={}",
        root.join(".bpc").join("neuro_gpu_snn.bin").display()
    );
    Ok(())
}
