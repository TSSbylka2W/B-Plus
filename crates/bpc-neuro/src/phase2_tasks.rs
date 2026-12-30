use crate::neuro_agent::AgentTask;
use crate::verify_pool::CodeLanguage;

const NAMES: [&str; 20] = [
    "add_pair",
    "subtract_pair",
    "multiply_pair",
    "combine_pair",
    "merge_pair",
    "mix_pair",
    "shift_pair",
    "scale_pair",
    "offset_pair",
    "adjust_pair",
    "balance_pair",
    "weight_pair",
    "sum_three",
    "fold_three",
    "blend_three",
    "compose_three",
    "equal_pair",
    "same_pair",
    "noop_pair",
    "reset_pair",
];

fn params_for(index: usize) -> &'static str {
    if index >= 18 {
        ""
    } else if index >= 16 {
        "left_value: i64, right_value: i64"
    } else if index >= 12 {
        "first_value: i64, second_value: i64, third_value: i64"
    } else {
        "first_value: i64, second_value: i64"
    }
}

fn return_for(index: usize) -> &'static str {
    if index >= 18 {
        ""
    } else if index >= 16 {
        " -> bool"
    } else {
        " -> i64"
    }
}

fn make_task(language: CodeLanguage, index: usize, name: &str) -> AgentTask {
    let prefix = match language {
        CodeLanguage::Rust => "pub fn ",
        CodeLanguage::BPlus => "fn ",
    };
    let signature = format!(
        "{prefix}{name}({}){}",
        params_for(index),
        return_for(index)
    );
    let extension = match language {
        CodeLanguage::Rust => "rs",
        CodeLanguage::BPlus => "bplus",
    };
    let target = format!("src/phase2/{}_{name}.{extension}", language.label());
    AgentTask::new(language, &target, &signature)
}

pub fn phase2_tasks() -> Vec<AgentTask> {
    let mut tasks = Vec::with_capacity(NAMES.len() * 2);
    for (index, name) in NAMES.iter().enumerate() {
        tasks.push(make_task(CodeLanguage::BPlus, index, name));
        tasks.push(make_task(CodeLanguage::Rust, index, name));
    }
    tasks
}

#[cfg(test)]
mod tests {
    use super::phase2_tasks;

    #[test]
    fn builds_forty_diverse_tasks() {
        let tasks = phase2_tasks();
        assert_eq!(tasks.len(), 40);
        let rust = tasks
            .iter()
            .filter(|task| task.language == crate::verify_pool::CodeLanguage::Rust)
            .count();
        assert_eq!(rust, 20);
    }
}
