use crate::neuro_agent_plan::TaskIntent;

pub fn threshold_param(params: &[(String, String)]) -> Option<String> {
    params.iter().skip(1).find_map(|(name, _)| {
        let lower = name.to_lowercase();
        if lower.contains("threshold")
            || lower.contains("limit")
            || lower.contains("bound")
            || lower.contains("cap")
        {
            Some(name.clone())
        } else {
            None
        }
    })
}

pub fn clamp_bounds(params: &[(String, String)]) -> Option<(String, String)> {
    if params.len() < 3 {
        return None;
    }
    let low_match = params.iter().skip(1).find_map(|(name, _)| {
        let lower = name.to_lowercase();
        if lower.starts_with("min")
            || lower.starts_with("low")
            || lower.starts_with("from")
            || lower == "lo"
        {
            Some(name.clone())
        } else {
            None
        }
    });
    let high_match = params.iter().skip(1).find_map(|(name, _)| {
        let lower = name.to_lowercase();
        if lower.starts_with("max")
            || lower.starts_with("high")
            || lower.starts_with("to")
            || lower == "hi"
        {
            Some(name.clone())
        } else {
            None
        }
    });
    match (low_match, high_match) {
        (Some(low), Some(high)) if low != high => Some((low, high)),
        _ => Some((params[1].0.clone(), params[2].0.clone())),
    }
}

pub fn branch_required(intent: TaskIntent) -> bool {
    matches!(
        intent,
        TaskIntent::Classify
            | TaskIntent::Clamp
            | TaskIntent::Max
            | TaskIntent::Min
            | TaskIntent::Absolute
    )
}
