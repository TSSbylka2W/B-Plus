use crate::decoder_guard::delimiter_balance;
use crate::neuro_agent::AgentTask;

const FALLBACK_LIMIT: usize = 2;

pub fn select(task: &AgentTask, sources: &[String]) -> Vec<(usize, String)> {
    let contract = crate::decoder_guard::parse_contract(&task.signature);
    let mut out: Vec<(usize, String)> = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        let trimmed = source.trim();
        if trimmed.is_empty() || delimiter_balance(source) != Some(0) {
            continue;
        }
        if !contract.name.is_empty() && !source.contains(&contract.name) {
            continue;
        }
        out.push((index, source.clone()));
        if out.len() >= FALLBACK_LIMIT {
            break;
        }
    }
    if out.is_empty() {
        for (index, source) in sources.iter().enumerate() {
            if !source.trim().is_empty() && delimiter_balance(source) == Some(0) {
                out.push((index, source.clone()));
            }
            if out.len() >= FALLBACK_LIMIT {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::select_top;
    use crate::neuro_agent::AgentTask;
    use crate::neuro_agent_plan::plan_task;
    use crate::verify_pool_types::CodeLanguage;

    #[test]
    fn returns_rescue_candidates_when_filter_rejects_all() {
        let task = AgentTask::new(
            CodeLanguage::BPlus,
            "src/add.bplus",
            "fn add(left: i64, right: i64) -> i64",
        )
        .with_spec("Add two numbers.");
        let plan = plan_task(&task, "");
        let sources = vec!["fn add(left: i64, right: i64) -> i64 {\n    return 0\n}\n".to_owned()];
        let filtered = select_top(&task, &plan, sources, 16);
        assert_eq!(filtered.len(), 1);
    }
}
