use crate::neuro_agent_plan::{TaskIntent, TaskPlan};

fn params_failure(body: &str, names: &[String]) -> Option<String> {
    if !names.is_empty()
        && !crate::neuro_agent_semantic_util::all_params_used_in(body, names)
    {
        Some("all parameters must participate in the result".to_owned())
    } else {
        None
    }
}

fn linear_failure(
    plan: &TaskPlan,
    body: &str,
    names: &[String],
    operator: &str,
    message: &str,
) -> Option<String> {
    if !body.contains(operator) && names.len().saturating_add(plan.constants.len()) > 1 {
        Some(message.to_owned())
    } else {
        params_failure(body, names)
    }
}

fn has_comparison(body: &str) -> bool {
    body.contains('<') || body.contains('>')
}

pub fn intent_failure(
    plan: &TaskPlan,
    body: &str,
    names: &[String],
) -> Option<String> {
    match plan.intent {
        TaskIntent::Add => linear_failure(
            plan,
            body,
            names,
            "+",
            "add task requires addition operator",
        ),
        TaskIntent::Generic => params_failure(body, names),
        TaskIntent::Subtract => linear_failure(
            plan,
            body,
            names,
            "-",
            "subtract task requires subtraction operator",
        ),
        TaskIntent::Multiply => linear_failure(
            plan,
            body,
            names,
            "*",
            "multiply task requires multiplication operator",
        ),
        TaskIntent::CompareEqual => {
            if !body.contains("==") && !body.contains("!=") {
                Some("equality task requires equality comparison".to_owned())
            } else {
                params_failure(body, names)
            }
        }
        TaskIntent::CompareOrder => {
            if !has_comparison(body) {
                Some("order task requires relational comparison".to_owned())
            } else {
                params_failure(body, names)
            }
        }
        TaskIntent::Classify | TaskIntent::Clamp => {
            if !has_comparison(body) {
                Some("conditional task requires comparison guards".to_owned())
            } else {
                params_failure(body, names)
            }
        }
        TaskIntent::Max | TaskIntent::Min => {
            if !has_comparison(body) {
                Some("min/max task requires a conditional comparison".to_owned())
            } else {
                params_failure(body, names)
            }
        }
        TaskIntent::Absolute => {
            if !body.contains('-') || !has_comparison(body) {
                Some("absolute task requires a sign branch and subtraction".to_owned())
            } else {
                params_failure(body, names)
            }
        }
        TaskIntent::SumLoop => {
            if !crate::neuro_agent_semantic_util::has_loop_in(body) {
                Some("sum loop task requires a for or while loop".to_owned())
            } else if !body.contains('+') {
                Some("sum loop task requires accumulation".to_owned())
            } else {
                params_failure(body, names)
            }
        }
        TaskIntent::Reset | TaskIntent::Noop => None,
    }
}
