use crate::brain_distill::{DistillExample, encode_example};
use crate::brain_model_slice::CONTEXT_TOKEN_LIMIT;
use crate::code_tokenizer::CodeTokenizer;
use crate::decoder_guard::header_text;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_bplus;
use crate::neuro_agent_codegen_rust;
use crate::neuro_agent_plan::{TaskPlan, plan_task};
use crate::verify_pool_types::CodeLanguage;
use std::collections::BTreeSet;

fn push_unique(out: &mut Vec<String>, source: String) {
    if source.trim().is_empty() || out.iter().any(|item| item == &source) {
        return;
    }
    out.push(source);
}

fn template_candidates(task: &AgentTask, plan: &TaskPlan) -> Vec<String> {
    match task.language {
        CodeLanguage::BPlus => neuro_agent_codegen_bplus::candidates(task, plan),
        CodeLanguage::Rust => neuro_agent_codegen_rust::candidates(task, plan),
    }
}

fn teacher_candidates(task: &AgentTask, plan: &TaskPlan) -> Vec<String> {
    let mut out = Vec::new();
    let text = task.task.as_deref().unwrap_or("");
    for source in crate::neuro_agent_constraints::constraint_candidates(task, plan, text) {
        push_unique(&mut out, source);
    }
    for source in crate::neuro_agent_ir_codegen::ir_candidates(task, plan) {
        push_unique(&mut out, source);
    }
    for source in crate::typed_synth::candidates(task, "") {
        push_unique(&mut out, source);
    }
    for source in template_candidates(task, plan) {
        push_unique(&mut out, source);
    }
    out
}

fn candidate_verified(task: &AgentTask, source: &str) -> bool {
    if !crate::neuro_agent_signature::matches(source, &task.signature) {
        return false;
    }
    if task.test.is_none() && task.task.is_none() {
        return true;
    }
    crate::iron_oracle::verify_task_reward(task, source).passed
}

pub fn teacher_source(task: &AgentTask) -> Option<String> {
    let plan = plan_task(task, "");
    teacher_candidates(task, &plan)
        .into_iter()
        .find(|candidate| candidate_verified(task, candidate))
}

fn header_of(task: &AgentTask) -> String {
    let clean = header_text(&task.signature);
    if clean.contains("fn ") || clean.contains("struct ") {
        clean
    } else {
        match task.language {
            CodeLanguage::Rust => "pub fn solution() -> i64".to_owned(),
            CodeLanguage::BPlus => "fn solution() -> i64".to_owned(),
        }
    }
}

pub fn prompt_for(language: CodeLanguage, signature: &str, task: &str) -> String {
    let clean = header_text(signature);
    let header = if clean.contains("fn ") || clean.contains("struct ") {
        clean
    } else {
        match language {
            CodeLanguage::Rust => "pub fn solution() -> i64".to_owned(),
            CodeLanguage::BPlus => "fn solution() -> i64".to_owned(),
        }
    };
    format!("{header} {task}  ")
}

pub fn prompt_text(task: &AgentTask) -> String {
    prompt_for(
        task.language,
        &task.signature,
        task.task.as_deref().unwrap_or(""),
    )
}

pub fn build_examples(tasks: &[AgentTask], limit: usize) -> Vec<DistillExample> {
    let tokenizer = CodeTokenizer::seeded();
    let mut out = Vec::new();
    let limit = limit.min(CONTEXT_TOKEN_LIMIT.saturating_mul(4));
    for task in tasks {
        if out.len() >= limit {
            break;
        }
        let Some(source) = teacher_source(task) else {
            continue;
        };
        let prompt = prompt_text(task);
        if let Some(example) = encode_example(&tokenizer, &prompt, &source) {
            out.push(example);
        }
    }
    out
}

pub fn hard_distill_tasks(seed: u64) -> Vec<AgentTask> {
    let mut tasks = Vec::new();
    for case in crate::hard_exam::all_cases() {
        tasks.push(crate::hard_exam::task_for(case, seed, 4, 2));
    }
    tasks
}

pub fn phase2_distill_tasks(seed: u64) -> Vec<AgentTask> {
    let mut tasks = crate::curriculum::curriculum_tasks(seed);
    tasks.extend(crate::phase2_tasks::phase2_tasks());
    tasks.extend(crate::phase2_random::random_training_tasks(seed, 8));
    tasks.extend(crate::phase2_primitives::primitive_training_tasks(seed, 6));
    tasks
}

fn task_identity(task: &AgentTask) -> String {
    format!(
        "{}|{}|{}",
        task.target_file,
        task.signature,
        task.task.as_deref().unwrap_or("")
    )
}

fn push_task(seen: &mut BTreeSet<String>, tasks: &mut Vec<AgentTask>, task: AgentTask) {
    if seen.insert(task_identity(&task)) {
        tasks.push(task);
    }
}

pub fn collect_distill_tasks(seed: u64, limit: usize) -> Vec<AgentTask> {
    let rounds = limit.saturating_div(4).clamp(4, 256);
    let primitive_rounds = limit.saturating_div(18).clamp(4, 32);
    let mut visited = BTreeSet::new();
    let mut tasks = Vec::new();
    for round in 0_u64..u64::try_from(primitive_rounds).unwrap_or(4) {
        let local_seed = seed.wrapping_add(round.wrapping_mul(0x517c_c1b7_2722_0a95));
        for task in crate::phase2_primitives::primitive_training_tasks(local_seed, 10) {
            push_task(&mut visited, &mut tasks, task);
        }
    }
    for round in 0_u64..u64::try_from(rounds).unwrap_or(4) {
        let local_seed = seed.wrapping_add(round.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        for task in hard_distill_tasks(local_seed)
            .into_iter()
            .chain(phase2_distill_tasks(local_seed))
        {
            push_task(&mut visited, &mut tasks, task);
        }
    }
    tasks
}

pub fn run_distill(
    root: &std::path::Path,
    epochs: usize,
    limit: usize,
    seed: u64,
) -> crate::Result<crate::brain_distill::DistillReport> {
    let tasks = collect_distill_tasks(seed, limit.max(1));
    let mut examples = build_examples(&tasks, limit);
    examples.extend(crate::std_idiom_examples::examples(
        crate::std_idiom_examples::STD_IDIOM_TARGET,
    ));
    let tokenizer = CodeTokenizer::seeded();
    let mut brain = crate::brain_model::BrainModel::load_for_root(root)?;
    let config = crate::brain_distill::DistillConfig {
        epochs,
        ..crate::brain_distill::DistillConfig::default()
    };
    let mut report = crate::brain_distill::train_teacher_forced(
        &mut brain,
        &tokenizer,
        &examples,
        &config,
    );
    let improved = report.correct_after > report.correct_before
        || report.loss_after_milli < report.loss_before_milli;
    brain.save_for_root(root)?;
    if improved {
        crate::golden::save_golden(root, &brain)?;
        report.golden_updated = true;
    }
    Ok(report)
}

#[cfg(test)]
#[path = "distill_data_tests.rs"]
mod tests;
