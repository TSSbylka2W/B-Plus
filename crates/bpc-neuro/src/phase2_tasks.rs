use crate::neuro_agent::AgentTask;
use crate::verify_pool::CodeLanguage;

const STAGES: [&[&str]; 6] = [
    &["noop_pair", "reset_pair"],
    &["add_pair", "subtract_pair"],
    &["multiply_pair", "combine_pair", "merge_pair", "mix_pair"],
    &[
        "shift_pair",
        "scale_pair",
        "offset_pair",
        "adjust_pair",
        "balance_pair",
        "weight_pair",
    ],
    &["sum_three", "fold_three", "blend_three", "compose_three"],
    &["equal_pair", "same_pair"],
];

fn params_for(name: &str) -> &'static str {
    match name {
        "noop_pair" | "reset_pair" => "",
        "equal_pair" | "same_pair" => "left_value: i64, right_value: i64",
        "sum_three" | "fold_three" | "blend_three" | "compose_three" => {
            "first_value: i64, second_value: i64, third_value: i64"
        }
        _ => "first_value: i64, second_value: i64",
    }
}

fn return_for(name: &str) -> &'static str {
    if matches!(name, "equal_pair" | "same_pair") {
        " -> bool"
    } else {
        " -> i64"
    }
}

fn make_task(language: CodeLanguage, name: &str) -> AgentTask {
    let prefix = match language {
        CodeLanguage::Rust => "pub fn ",
        CodeLanguage::BPlus => "fn ",
    };
    let signature = format!(
        "{prefix}{name}({}){}",
        params_for(name),
        return_for(name)
    );
    let extension = match language {
        CodeLanguage::Rust => "rs",
        CodeLanguage::BPlus => "bplus",
    };
    let target = format!("src/phase2/{}_{name}.{extension}", language.label());
    AgentTask::new(language, &target, &signature)
}

pub fn phase2_tasks() -> Vec<AgentTask> {
    let mut tasks = Vec::new();
    for stage in STAGES {
        for name in stage {
            tasks.push(make_task(CodeLanguage::BPlus, name));
            tasks.push(make_task(CodeLanguage::Rust, name));
        }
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
        assert!(tasks.first().is_some_and(|task| task.signature.contains("()")));
        assert!(tasks.get(38).is_some_and(|task| task.signature.contains("-> bool")));
    }
}
