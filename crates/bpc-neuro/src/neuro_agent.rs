use crate::brain_model::{BrainModel, BrainShape};
use crate::neuro_agent_react::run_react;
use crate::vault_bridge::VaultUpdate;
use crate::verify_pool_types::CodeLanguage;
use crate::{NeuroError, Result};
use std::path::Path;
pub const DEFAULT_AGENT_BATCH: usize = 128;
pub const DEFAULT_AGENT_ITERATIONS: usize = 8;
pub const TOP_FEEDBACK: usize = 8;
const AGENT_NEURONS: usize = 64;
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EditMode {
    #[default]
    Create,
    InsertFn,
    ReplaceFn,
    PatchSpan,
}

impl EditMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "create" | "new" | "write" | "" => Some(Self::Create),
            "insert_fn" | "insert-fn" | "insert" => Some(Self::InsertFn),
            "replace_fn" | "replace-fn" | "replace" => Some(Self::ReplaceFn),
            "patch_span" | "patch-span" | "patch" => Some(Self::PatchSpan),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::InsertFn => "insert_fn",
            Self::ReplaceFn => "replace_fn",
            Self::PatchSpan => "patch_span",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct QualityPolicy {
    pub zero_alloc: bool,
    pub forbid_panic: bool,
    pub require_simd: bool,
    pub max_instructions: Option<u32>,
    pub max_stack_bytes: Option<u32>,
}

impl QualityPolicy {
    #[must_use]
    pub const fn no_alloc() -> Self {
        Self {
            zero_alloc: true,
            forbid_panic: true,
            require_simd: false,
            max_instructions: None,
            max_stack_bytes: None,
        }
    }

    #[must_use]
    pub const fn with_simd(mut self) -> Self {
        self.require_simd = true;
        self
    }

    #[must_use]
    pub const fn with_max_instructions(mut self, limit: u32) -> Self {
        self.max_instructions = Some(limit);
        self
    }

    #[must_use]
    pub const fn with_max_stack(mut self, limit: u32) -> Self {
        self.max_stack_bytes = Some(limit);
        self
    }

    #[must_use]
    pub const fn enabled(self) -> bool {
        self.zero_alloc
            || self.forbid_panic
            || self.require_simd
            || self.max_instructions.is_some()
            || self.max_stack_bytes.is_some()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentTask {
    pub language: CodeLanguage,
    pub target_file: String,
    pub signature: String,
    pub seed: u64,
    pub task: Option<String>,
    pub test: Option<String>,
    pub batch: usize,
    pub iterations: usize,
    pub cargo_check: bool,
    pub optimize: bool,
    pub quality: QualityPolicy,
    pub seed_source: Option<String>,
    pub write_target: bool,
    pub edit_mode: EditMode,
    pub patch_start: Option<u32>,
    pub patch_end: Option<u32>,
}

impl AgentTask {
    pub fn new(language: CodeLanguage, target_file: &str, signature: &str) -> Self {
        Self {
            language,
            target_file: target_file.to_owned(),
            signature: signature.to_owned(),
            seed: 0,
            task: None,
            test: None,
            batch: DEFAULT_AGENT_BATCH,
            iterations: DEFAULT_AGENT_ITERATIONS,
            cargo_check: false,
            optimize: false,
            quality: QualityPolicy::default(),
            seed_source: None,
            write_target: true,
            edit_mode: EditMode::Create,
            patch_start: None,
            patch_end: None,
        }
    }

    #[must_use]
    pub fn with_test(mut self, test: &str) -> Self {
        self.test = Some(test.to_owned());
        self
    }

    #[must_use]
    pub fn with_prompt(mut self, prompt: &str) -> Self {
        self.task = Some(prompt.to_owned());
        self
    }

    #[must_use]
    pub fn with_spec(self, spec: &str) -> Self {
        self.with_prompt(spec)
    }

    #[must_use]
    pub fn with_quality(mut self, quality: QualityPolicy) -> Self {
        self.quality = quality;
        self
    }

    pub fn validate(&self) -> Result<()> {
        if self.target_file.trim().is_empty() {
            return Err(NeuroError::Model("agent target file is empty".to_owned()));
        }
        if self.signature.trim().is_empty() {
            return Err(NeuroError::Model("agent signature is empty".to_owned()));
        }
        if self.batch == 0 || self.batch > 512 {
            return Err(NeuroError::Model("agent batch out of range".to_owned()));
        }
        if self.iterations == 0 || self.iterations > 8 {
            return Err(NeuroError::Model(
                "agent iterations must be in 1..=8".to_owned(),
            ));
        }
        if let (Some(start), Some(end)) = (self.patch_start, self.patch_end)
            && end < start
        {
            return Err(NeuroError::Model(
                "agent patch span end precedes start".to_owned(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AgentOutcome {
    pub success: bool,
    pub iterations: usize,
    pub batch: usize,
    pub best_reward_milli: i32,
    pub diagnostics: String,
    pub code: String,
    pub written_path: String,
    pub backend: String,
    pub stdp_updates: usize,
    pub vault_update: VaultUpdate,
    pub vault_query: String,
    pub vault_nodes: usize,
    pub vault_context: String,
    pub plan: Vec<String>,
    pub trace: Vec<String>,
    pub semantic: String,
    pub semantic_passed: bool,
    pub solved_by: String,
    pub optimization_formulas: Vec<String>,
    pub optimizations_applied: Vec<String>,
    pub baseline_cost: i64,
    pub optimized_cost: i64,
    pub elapsed_ms: u64,
    pub vault_ms: u64,
    pub gpu_ms: u64,
    pub verify_ms: u64,
    pub token_count: usize,
    pub tok_s: u64,
    pub prompt_tokens: Vec<u32>,
    pub bottom_up_functions: usize,
    pub bottom_up_verified: usize,
    pub bottom_up_stored: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct AgentMeta {
    pub vault_query: String,
    pub vault_nodes: usize,
    pub vault_context: String,
    pub plan: Vec<String>,
    pub trace: Vec<String>,
    pub semantic: String,
    pub semantic_passed: bool,
    pub solved_by: String,
    pub optimization_formulas: Vec<String>,
    pub optimizations_applied: Vec<String>,
    pub baseline_cost: i64,
    pub optimized_cost: i64,
    pub elapsed_ms: u64,
    pub vault_ms: u64,
    pub gpu_ms: u64,
    pub verify_ms: u64,
    pub token_count: usize,
    pub prompt_tokens: Vec<u32>,
    pub cases: Vec<crate::neuro_agent_cegis_expr::Case>,
}

fn load_or_init_brain(root: &Path) -> Result<BrainModel> {
    if let Ok(model) = BrainModel::load_for_root(root) {
        return Ok(model);
    }
    let shape = BrainShape::for_neurons(AGENT_NEURONS)?;
    BrainModel::new(shape)
}

pub fn run_agent_task(root: &Path, task: &AgentTask) -> Result<AgentOutcome> {
    task.validate()?;
    let mut brain = load_or_init_brain(root)?;
    let outcome = run_agent_task_on_brain(root, task, &mut brain)?;
    let _ = brain.save_for_root(root);
    Ok(outcome)
}

pub fn run_agent_task_on_brain(
    root: &Path,
    task: &AgentTask,
    brain: &mut BrainModel,
) -> Result<AgentOutcome> {
    task.validate()?;
    let mut outcome = run_react(root, task, brain)?;
    if outcome.success && !outcome.code.trim().is_empty() {
        let steps = crate::online_distill::online_steps_from_env();
        let report = crate::online_distill::distill_task(task, &outcome.code, brain, steps);
        if report.paired {
            outcome.stdp_updates = outcome
                .stdp_updates
                .saturating_add(report.stdp_updates)
                .saturating_add(report.teacher_updates);
            outcome.trace.push(format!(
                "OnlineDistill steps={} teacher_updates={} stdp_updates={} backend={} correct={}->{}",
                report.epochs,
                report.teacher_updates,
                report.stdp_updates,
                report.backend,
                report.correct_before,
                report.correct_after
            ));
        }
    }
    Ok(outcome)
}

pub fn run_agent_task_react(
    root: &Path,
    task: &AgentTask,
    brain: &mut BrainModel,
) -> Result<AgentOutcome> {
    task.validate()?;
    run_react(root, task, brain)
}

#[cfg(test)]
#[path = "neuro_agent_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "neuro_agent_attached_tests.rs"]
mod attached_tests;

#[cfg(test)]
#[path = "neuro_agent_extra_tests.rs"]
mod extra_tests;
