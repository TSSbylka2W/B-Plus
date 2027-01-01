use bpc_neuro::brain_distill::{
    DistillConfig, DistillExample, encode_example, train_teacher_forced,
};
use bpc_neuro::brain_model::BrainModel;
use bpc_neuro::code_tokenizer::CodeTokenizer;
use bpc_neuro::distill_data::{collect_distill_tasks, prompt_text, teacher_source};
use bpc_neuro::neuro_agent::AgentTask;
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

fn main() -> Result<(), String> {
    let tokenizer = CodeTokenizer::seeded();
    let started = Instant::now();
    let tasks = collect_distill_tasks(SEED, LIMIT);
    let (examples, counts, response_tokens) = build_with_stats(&tokenizer, &tasks);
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
    brain
        .save_for_root(root)
        .map_err(|error| error.to_string())?;
    println!(
        "saved={}",
        root.join(".bpc").join("neuro_gpu_snn.bin").display()
    );
    Ok(())
}
