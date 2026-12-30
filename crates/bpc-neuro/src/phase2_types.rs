use crate::verify_pool::CodeLanguage;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Phase2Config {
    pub batch: usize,
    pub iterations: usize,
    pub max_tasks: usize,
    pub clippy: bool,
}

impl Default for Phase2Config {
    fn default() -> Self {
        Self {
            batch: 8,
            iterations: 2,
            max_tasks: 40,
            clippy: true,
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
    pub backend: String,
    pub saved_weights: String,
    pub elapsed_ms: u128,
    pub results: Vec<Phase2TaskResult>,
}
