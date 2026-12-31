use crate::verify_pool::CodeLanguage;

pub const DEFAULT_PHASE2_BATCH: usize = 256;
pub const DEFAULT_FORMULA_BATCH: usize = 256;
pub const DEFAULT_FORMULA_SEEDS: usize = 24;
pub const DEFAULT_DISTILL_EPOCHS: usize = 1;
pub const DEFAULT_DISTILL_EXAMPLES: usize = 24;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Phase2Config {
    pub batch: usize,
    pub iterations: usize,
    pub max_tasks: usize,
    pub clippy: bool,
    pub formula_batch: usize,
    pub formula_seeds: usize,
    pub distill_epochs: usize,
    pub distill_max_examples: usize,
}

impl Default for Phase2Config {
    fn default() -> Self {
        Self {
            batch: DEFAULT_PHASE2_BATCH,
            iterations: 2,
            max_tasks: 40,
            clippy: true,
            formula_batch: DEFAULT_FORMULA_BATCH,
            formula_seeds: DEFAULT_FORMULA_SEEDS,
            distill_epochs: DEFAULT_DISTILL_EPOCHS,
            distill_max_examples: DEFAULT_DISTILL_EXAMPLES,
        }
    }
}

impl Phase2Config {
    pub fn validate(&self) -> crate::Result<()> {
        if self.batch == 0 || self.batch > 512 {
            return Err(crate::NeuroError::Model(
                "phase2 batch out of range".to_owned(),
            ));
        }
        if self.iterations == 0 || self.iterations > 8 {
            return Err(crate::NeuroError::Model(
                "phase2 iterations out of range".to_owned(),
            ));
        }
        if self.max_tasks == 0 {
            return Err(crate::NeuroError::Model(
                "phase2 max_tasks must be positive".to_owned(),
            ));
        }
        if self.formula_seeds > 64 {
            return Err(crate::NeuroError::Model(
                "phase2 formula_seeds out of range".to_owned(),
            ));
        }
        if self.formula_seeds > 0 && (self.formula_batch == 0 || self.formula_batch > 512) {
            return Err(crate::NeuroError::Model(
                "phase2 formula_batch out of range".to_owned(),
            ));
        }
        if self.distill_epochs > 64 {
            return Err(crate::NeuroError::Model(
                "phase2 distill_epochs out of range".to_owned(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Phase2TaskResult {
    pub index: usize,
    pub name: String,
    pub language: CodeLanguage,
    pub success: bool,
    pub iterations: usize,
    pub best_reward_milli: i32,
    pub stdp_updates: usize,
    pub backend: String,
    pub clippy_checked: bool,
    pub clippy_passed: bool,
    pub diagnostics: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Phase2Report {
    pub tasks: usize,
    pub bplus_tasks: usize,
    pub rust_tasks: usize,
    pub passed: usize,
    pub failed: usize,
    pub clippy_checked: usize,
    pub clippy_passed: usize,
    pub stdp_updates: usize,
    pub total_iterations: usize,
    pub formula_seeds: usize,
    pub formula_variants: usize,
    pub formula_verified: usize,
    pub formula_improved: usize,
    pub formula_saved: usize,
    pub formula_best_reward_milli: i32,
    pub formula_stdp_updates: usize,
    pub formula_backend: String,
    pub distill_examples: usize,
    pub distill_targets: usize,
    pub distill_correct_before: usize,
    pub distill_correct_after: usize,
    pub distill_accuracy_before_milli: i64,
    pub distill_accuracy_after_milli: i64,
    pub distill_loss_before_milli: i64,
    pub distill_loss_after_milli: i64,
    pub distill_updates: usize,
    pub distill_ops: usize,
    pub distill_backend: String,
    pub backend: String,
    pub saved_weights: String,
    pub elapsed_ms: u128,
    pub results: Vec<Phase2TaskResult>,
}
