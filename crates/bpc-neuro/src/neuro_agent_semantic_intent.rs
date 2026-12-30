use crate::neuro_agent_plan::{TaskIntent, TaskPlan};

fn linear_failure(
    plan: &TaskPlan,
    source: &str,
    names: &[String],
    operator: &str,
    message: &str,
) -> Option<String> {
    if !source.contains(operator) && names.len().saturating_add(plan.constants.len()) > 1 {
        Some(message.to_owned())
    } else if !names.is_empty() && !crate::neuro_agent_semantic_util::all_params_used(source, names)
    {
        Some("all parameters must participate in the result".to_owned())
    } else {
        None
    }
}

pub fn intent_failure(
    plan: &TaskPlan,
    source: &str,
    names: &[String],
) -> Option<String> {
    match plan.intent {
        TaskIntent::Add => linear_failure(
            plan,
            source,
            names,
            "+",
            "add task requires addition operator",
        ),
        TaskIntent::Generic => {
            if !names.is_empty()
                && !crate::neuro_agent_semantic_util::all_params_used(source, names)
            {
                Some("all parameters must participate in the result".to_owned())
            } else {
                None
            }
        }
        TaskIntent::Subtract => linear_failure(
            plan,
            source,
            names,
            "-",
            "subtract task requires subtraction operator",
        ),
        TaskIntent::Multiply => linear_failure(
            plan,
            source,
            names,
            "*",
            "multiply task requires multiplication operator",
        ),
        TaskIntent::CompareEqual => {
            if source.contains("==") || source.contains("!=") {
                None
            } else {
                Some("equality task requires equality comparison".to_owned())
            }
        }
        TaskIntent::CompareOrder => {
            if ["<", ">", "<=", ">="]
                .iter()
                .any(|operator| source.contains(operator))
            {
                None
            } else {
                Some("order task requires relational comparison".to_owned())
            }
        }
        TaskIntent::Classify | TaskIntent::Clamp => {
            if !source.contains('<') && !source.contains('>') {
                Some("conditional task requires comparison guards".to_owned())
            } else {
                None
            }
        }
        TaskIntent::Max | TaskIntent::Min => {
            if !source.contains('<') && !source.contains('>') {
                Some("min/max task requires a conditional comparison".to_owned())
            } else if !names.is_empty()
                && !crate::neuro_agent_semantic_util::all_params_used(source, names)
            {
                Some("min/max task must use its parameters".to_owned())
            } else {
                None
            }
        }
        TaskIntent::Absolute => {
            if !source.contains('-') || (!source.contains('<') && !source.contains('>')) {
                Some("absolute task requires a sign branch and subtraction".to_owned())
            } else {
                None
            }
        }
        TaskIntent::SumLoop => {
            if !crate::neuro_agent_semantic_util::has_loop(source) {
                Some("sum loop task requires a for or while loop".to_owned())
            } else if !source.contains('+') {
                Some("sum loop task requires accumulation".to_owned())
            } else if !names.is_empty()
                && !crate::neuro_agent_semantic_util::all_params_used(source, names)
            {
                Some("sum loop must use its parameters".to_owned())
            } else {
                None
            }
        }
        TaskIntent::Reset | TaskIntent::Noop => None,
    }
}
