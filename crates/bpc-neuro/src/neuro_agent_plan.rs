use crate::decoder_guard::parse_contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_label::classify_labels;
use crate::neuro_agent_numbers::{find_range, find_threshold};
use crate::neuro_agent_plan_intent::detect_intent;
use crate::neuro_agent_plan_parts::Analysis;

pub use crate::neuro_agent_plan_text::build_vault_query as vault_query_for;
pub use crate::neuro_agent_plan_types::{TaskIntent, TaskPlan};
pub const DEFAULT_THRESHOLD: i64 = 10;

fn resolve_intent(
    name: &str,
    combined: &str,
    return_type: &str,
    has_params: bool,
    has_array: bool,
) -> TaskIntent {
    let intent = detect_intent(name, combined, return_type, has_params);
    if has_array && matches!(intent, TaskIntent::Add | TaskIntent::Generic) {
        TaskIntent::SumLoop
    } else {
        intent
    }
}

fn find_array(params: &[(String, String)]) -> Option<(&str, &str)> {
    params
        .iter()
        .find(|(_, ty)| {
            let trimmed = ty.trim();
            trimmed.starts_with('[') || trimmed.starts_with("&[") || trimmed.starts_with("Vec<")
        })
        .map(|(name, ty)| (name.as_str(), ty.as_str()))
}

pub fn plan_task(task: &AgentTask, vault_context: &str) -> TaskPlan {
    let contract = parse_contract(&task.signature);
    let description = task.task.as_deref().unwrap_or("");
    let combined = format!("{} {} {}", contract.name, description, task.target_file);
    let lower = combined.to_lowercase();
    let description_lower = description.to_lowercase();
    let array = find_array(&contract.params);
    let intent = resolve_intent(
        &contract.name,
        &combined,
        &contract.return_type,
        !contract.params.is_empty(),
        array.is_some(),
    );
    let threshold_match = find_threshold(description);
    let threshold = threshold_match.unwrap_or(DEFAULT_THRESHOLD);
    let threshold_explicit = threshold_match.is_some_and(|value| value != 0);
    let labels = classify_labels(description, &lower);
    let (low, high) = find_range(description).unwrap_or((-DEFAULT_THRESHOLD, DEFAULT_THRESHOLD));
    let analysis = Analysis {
        task,
        contract: &contract,
        description,
        combined_lower: &lower,
        description_lower: &description_lower,
        intent,
        array,
        threshold,
        threshold_explicit,
        low,
        high,
        labels,
        vault_context,
    };
    analysis.build()
}
