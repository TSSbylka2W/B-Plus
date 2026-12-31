use crate::neuro_agent::AgentTask;
use crate::verify_pool_types::CodeLanguage;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CurriculumStage {
    Primitives,
    Structured,
    Hard,
}

impl CurriculumStage {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Primitives => "stage1_primitives",
            Self::Structured => "stage2_structured",
            Self::Hard => "stage3_hard",
        }
    }

    pub fn from_name(name: &str) -> Self {
        let lower = name.to_lowercase();
        if lower.contains("stage1") || lower.contains("primitive") {
            Self::Primitives
        } else if lower.contains("stage2") || lower.contains("structured") {
            Self::Structured
        } else {
            Self::Hard
        }
    }
}

fn primitive_tasks(seed: u64, count: usize) -> Vec<AgentTask> {
    let pool = crate::phase2_primitives::primitive_training_tasks(seed, count.max(1));
    let selected: Vec<AgentTask> = pool.into_iter().take(count).collect();
    selected
}

fn structured_tasks(seed: u64, count: usize) -> Vec<AgentTask> {
    let mut out = crate::phase2_random::random_training_tasks(seed, count);
    if out.len() < count {
        let remaining = count.saturating_sub(out.len());
        out.extend(
            crate::phase2_tasks::phase2_tasks()
                .into_iter()
                .take(remaining),
        );
    }
    out.truncate(count);
    out
}

fn hard_tasks(seed: u64, count: usize) -> Vec<AgentTask> {
    let cases = crate::hard_exam::all_cases();
    let mut out = Vec::new();
    for index in 0..count {
        if cases.is_empty() {
            break;
        }
        let case = cases.get(index % cases.len()).copied();
        if let Some(case) = case {
            let local_seed = seed.wrapping_add(
                u64::try_from(index)
                    .unwrap_or(0)
                    .wrapping_mul(0x9e37_79b9_7f4a_7c15),
            );
            out.push(crate::hard_exam::task_for(case, local_seed, 8, 2));
        }
    }
    out
}

pub fn stage_tasks(stage: CurriculumStage, seed: u64, count: usize) -> Vec<AgentTask> {
    if count == 0 {
        return Vec::new();
    }
    match stage {
        CurriculumStage::Primitives => primitive_tasks(seed, count),
        CurriculumStage::Structured => structured_tasks(seed, count),
        CurriculumStage::Hard => hard_tasks(seed, count),
    }
}

pub fn curriculum_tasks(seed: u64) -> Vec<AgentTask> {
    let mut out = stage_tasks(CurriculumStage::Primitives, seed, 8);
    out.extend(stage_tasks(
        CurriculumStage::Structured,
        seed ^ 0x51ed_270b,
        8,
    ));
    out.extend(stage_tasks(
        CurriculumStage::Hard,
        seed ^ 0x2545_f491,
        crate::hard_exam::all_cases().len(),
    ));
    out
}

pub fn class_curriculum_tasks(class: &str, seed: u64, count: usize) -> Vec<AgentTask> {
    let stage = CurriculumStage::from_name(class);
    stage_tasks(stage, seed, count)
}

pub fn stage_summary(tasks: &[AgentTask]) -> (usize, usize, usize) {
    let mut rust = 0_usize;
    let mut bplus = 0_usize;
    for task in tasks {
        match task.language {
            CodeLanguage::Rust => rust = rust.saturating_add(1),
            CodeLanguage::BPlus => bplus = bplus.saturating_add(1),
        }
    }
    (tasks.len(), rust, bplus)
}
