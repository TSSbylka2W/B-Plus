use crate::neuro_agent_plan::TaskPlan;
use crate::neuro_agent_semantic_util::semantic_message;
use crate::verify_pool_types::{Reward, VerifyDiagnostic, diagnostic_item};

pub fn semantic_check(plan: &TaskPlan, source: &str) -> Vec<VerifyDiagnostic> {
    let Some(message) = semantic_message(plan, source) else {
        return Vec::new();
    };
    let len = u32::try_from(source.len()).unwrap_or(u32::MAX);
    vec![diagnostic_item("E-SEM", &message, 0, len.min(1), false)]
}

pub fn semantic_summary(plan: &TaskPlan, source: &str) -> String {
    let diagnostics = semantic_check(plan, source);
    if diagnostics.is_empty() {
        format!("ok:{}", plan.intent.label())
    } else {
        diagnostics
            .iter()
            .map(|item| format!("{}:{}", item.code, item.message))
            .collect::<Vec<String>>()
            .join("; ")
    }
}

pub fn semantic_gate(plan: &TaskPlan, source: &str, reward: &Reward) -> Reward {
    if !reward.passed {
        return reward.clone();
    }
    let mut diagnostics = semantic_check(plan, source);
    diagnostics.extend(crate::neuro_agent_critic::architecture_check(plan, source));
    if diagnostics.is_empty() {
        return reward.clone();
    }
    let mut gated = Reward::from_diagnostics(diagnostics).with_dense(source, plan.language);
    gated.passed = false;
    gated
}
