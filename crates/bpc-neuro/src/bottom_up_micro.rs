use crate::batch_width;
use crate::bottom_up_plan::{MICRO_MAX_LINES, MICRO_MIN_LINES, MicroStep};
use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen::{CodeGenRequest, generate_sources};
use crate::neuro_agent_gen::{diagnostic_text, repair_source};
use crate::neuro_agent_plan::plan_task;
use crate::neuro_agent_refine::{feedback_context, refine_candidates};
use crate::spiking_attention::SpikingAttention;
use crate::verify_pool_types::{Reward, VerifyDiagnostic};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MicroResult {
    pub signature: String,
    pub source: String,
    pub verified: bool,
    pub in_band: bool,
    pub lines: usize,
    pub progress_milli: i32,
}

pub struct MicroCycle<'a> {
    pub brain: &'a BrainModel,
    pub tokenizer: &'a CodeTokenizer,
    pub attention: Option<&'a SpikingAttention>,
    pub vault: &'a str,
    pub gpu: bool,
    pub verify_workers: usize,
}

fn micro_task(parent: &AgentTask, step: &MicroStep, gpu: bool) -> AgentTask {
    let mut task = AgentTask::new(parent.language, &parent.target_file, &step.signature)
        .with_quality(parent.quality)
        .with_spec(&step.spec);
    task.batch = if gpu {
        batch_width::MICRO_GPU_BATCH
    } else {
        batch_width::MICRO_CPU_BATCH
    };
    task.iterations = 1;
    task.write_target = false;
    task.cargo_check = false;
    task.test = None;
    task
}

fn better(candidate: &Reward, current: &Reward) -> bool {
    let key = |reward: &Reward| (reward.passed, reward.value_milli, reward.progress_milli);
    key(candidate) > key(current)
}

fn verify_micro(task: &AgentTask, source: &str) -> Reward {
    if source.trim().is_empty() {
        return Reward::default();
    }
    crate::bottom_up_probe::verify_micro_candidate(task, source)
}

fn verify_sources(task: &AgentTask, sources: &[String], workers: usize) -> Vec<Reward> {
    if sources.is_empty() {
        return Vec::new();
    }
    let count = workers.clamp(1, sources.len());
    let next = Arc::new(AtomicUsize::new(0));
    let (sender, receiver) = mpsc::channel::<(usize, Reward)>();
    std::thread::scope(|scope| {
        for _ in 0..count {
            let next = Arc::clone(&next);
            let sender = sender.clone();
            scope.spawn(move || {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(source) = sources.get(index) else {
                        break;
                    };
                    let reward = verify_micro(task, source);
                    if sender.send((index, reward)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let mut results = vec![Reward::default(); sources.len()];
        for (index, reward) in receiver {
            if let Some(slot) = results.get_mut(index) {
                *slot = reward;
            }
        }
        results
    })
}

fn micro_iteration(
    cycle: &MicroCycle<'_>,
    task: &AgentTask,
    salt: usize,
    feedback_text: &str,
    feedback: &[VerifyDiagnostic],
    previous: Option<&str>,
) -> (Reward, String) {
    let plan = plan_task(task, cycle.vault);
    let request = CodeGenRequest {
        task,
        plan: &plan,
        vault: cycle.vault,
        feedback: feedback_text,
        brain: cycle.brain,
        tokenizer: cycle.tokenizer,
        attention: cycle.attention,
        batch: task.batch,
        salt,
        micro: true,
    };
    let (_, generated) = generate_sources(&request);
    let mut sources: Vec<String> = Vec::new();
    for source in generated {
        let repaired = repair_source(&source, feedback, &task.signature);
        if !sources.iter().any(|item| item == &repaired) {
            sources.push(repaired);
        }
    }
    if let Some(base) = previous {
        for candidate in refine_candidates(base, feedback_text) {
            let repaired = repair_source(&candidate, feedback, &task.signature);
            if !sources.iter().any(|item| item == &repaired) {
                sources.push(repaired);
            }
        }
    }
    let sources = crate::neuro_agent_filter::select_top(
        task,
        &plan,
        sources,
        batch_width::MICRO_VERIFY_TOP,
    );
    let rewards = verify_sources(task, &sources, cycle.verify_workers);
    let mut best = Reward::default();
    let mut best_source = String::new();
    for (source, reward) in sources.iter().zip(rewards) {
        if best_source.is_empty() || better(&reward, &best) {
            best = reward;
            best_source.clone_from(source);
        }
        if best.passed {
            break;
        }
    }
    (best, best_source)
}

pub fn run_micro_cycle(
    cycle: &MicroCycle<'_>,
    parent: &AgentTask,
    step: &MicroStep,
    index: usize,
) -> MicroResult {
    let task = micro_task(parent, step, cycle.gpu);
    let mut result = MicroResult {
        signature: step.signature.clone(),
        ..MicroResult::default()
    };
    let mut feedback_text = String::new();
    let mut feedback = Vec::new();
    let mut previous = String::new();
    for iteration in 0..2_usize {
        let salt = index
            .saturating_mul(31)
            .saturating_add(iteration.saturating_mul(7));
        let (reward, source) = micro_iteration(
            cycle,
            &task,
            salt,
            &feedback_text,
            &feedback,
            (!previous.is_empty()).then_some(previous.as_str()),
        );
        if source.is_empty() {
            break;
        }
        result.lines = source.lines().count();
        result.in_band = (MICRO_MIN_LINES..=MICRO_MAX_LINES).contains(&result.lines);
        result.progress_milli = reward.progress_milli.max(result.progress_milli);
        result.source.clone_from(&source);
        if reward.passed && result.lines >= 1 && result.lines <= MICRO_MAX_LINES {
            result.verified = true;
            break;
        }
        feedback = reward.diagnostics.clone();
        let text = diagnostic_text(&reward.diagnostics, &source);
        feedback_text = feedback_context(&text, &source);
        previous = source;
    }
    result
}
