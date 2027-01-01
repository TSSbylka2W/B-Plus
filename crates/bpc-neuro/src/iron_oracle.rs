use crate::neuro_agent::AgentTask;
use crate::verify_pool::DEFAULT_WORKERS;
use crate::verify_pool_types::{CodeLanguage, Reward, VerifyDiagnostic};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn verify_task_diagnostics(task: &AgentTask, source: &str) -> Vec<VerifyDiagnostic> {
    match task.language {
        CodeLanguage::Rust => crate::verify_rust_oracle::verify_rust_oracle(task, source),
        CodeLanguage::BPlus => crate::verify_bplus_oracle::verify_bplus_oracle(task, source),
    }
}

pub fn precheck_task_diagnostics(task: &AgentTask, source: &str) -> Vec<VerifyDiagnostic> {
    match task.language {
        CodeLanguage::Rust => crate::verify_rust_oracle::verify_rust_precheck(task, source),
        CodeLanguage::BPlus => crate::verify_bplus_oracle::verify_bplus_oracle(task, source),
    }
}

pub fn precheck_task_batch(
    task: &AgentTask,
    sources: &[String],
    workers: usize,
) -> Vec<Vec<VerifyDiagnostic>> {
    if sources.is_empty() {
        return Vec::new();
    }
    let count = workers.clamp(1, sources.len().min(DEFAULT_WORKERS));
    let next = Arc::new(AtomicUsize::new(0));
    let (sender, receiver) = std::sync::mpsc::channel::<(usize, Vec<VerifyDiagnostic>)>();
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
                    let diagnostics = precheck_task_diagnostics(task, source);
                    if sender.send((index, diagnostics)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let mut results = vec![Vec::new(); sources.len()];
        for (index, diagnostics) in receiver {
            if let Some(slot) = results.get_mut(index) {
                *slot = diagnostics;
            }
        }
        results
    })
}

pub fn verify_task_reward(task: &AgentTask, source: &str) -> Reward {
    let diagnostics = verify_task_diagnostics(task, source);
    let reward = Reward::from_diagnostics(diagnostics);
    reward.with_dense(source, task.language)
}

pub fn verify_task_batch(task: &AgentTask, sources: &[String], workers: usize) -> Vec<Reward> {
    if sources.is_empty() {
        return Vec::new();
    }
    let count = workers.clamp(1, sources.len().min(DEFAULT_WORKERS));
    let next = Arc::new(AtomicUsize::new(0));
    let (sender, receiver) = std::sync::mpsc::channel::<(usize, Reward)>();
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
                    let reward = verify_task_reward(task, source);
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
