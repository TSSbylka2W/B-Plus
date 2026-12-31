use crate::bottom_up_plan::MicroStep;
use crate::bottom_up_sigs::{chained_signature, helper_signature};
use crate::decoder_guard::Contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_ir::IrStmt;
use crate::neuro_agent_ir_codegen::render_expr_for;
use crate::neuro_agent_plan::TaskPlan;
use crate::verify_pool_types::CodeLanguage;

fn guard_rules(
    plan: &TaskPlan,
    language: CodeLanguage,
) -> Option<(Vec<(String, String)>, String)> {
    let mut guards = Vec::new();
    let mut fallback = None;
    for block in &plan.ir.blocks {
        for stmt in &block.stmts {
            match stmt {
                IrStmt::Guard { cond, ret } => {
                    guards.push((
                        render_expr_for(cond, true, language),
                        render_expr_for(ret, true, language),
                    ));
                }
                IrStmt::Return(expr) => {
                    fallback = Some(render_expr_for(expr, true, language));
                }
                _ => return None,
            }
        }
    }
    let fallback = fallback?;
    (!guards.is_empty()).then_some((guards, fallback))
}

fn sentinel_for(text: &str) -> i64 {
    let mut value = 9_000_000_001_i64;
    while text.contains(&value.to_string()) {
        value = value.saturating_add(1);
    }
    value
}

fn rules_text(rules: &[(String, String)], fallback: &str, prefix: Option<i64>) -> String {
    let mut parts: Vec<String> = rules
        .iter()
        .map(|(cond, ret)| format!("if {cond} return {ret}"))
        .collect();
    if let Some(sentinel) = prefix {
        parts.insert(0, format!("if prev != {sentinel} return prev"));
    }
    parts.push(format!("otherwise return {fallback}"));
    parts.join("\n")
}

pub fn branch_steps(
    task: &AgentTask,
    contract: &Contract,
    plan: &TaskPlan,
) -> Vec<MicroStep> {
    if plan.ir.explicit_rules == 0 {
        return Vec::new();
    }
    let Some((guards, fallback)) = guard_rules(plan, task.language) else {
        return Vec::new();
    };
    if guards.len() < 2 {
        return Vec::new();
    }
    let spec = task.task.as_deref().unwrap_or("");
    let sentinel = sentinel_for(spec);
    let half = guards.len() / 2;
    let first = &guards[..half];
    let second = &guards[half..];
    let ret = contract.return_type.trim();
    let step1_name = format!("{}_step1", contract.name);
    let step2_name = format!("{}_step2", contract.name);
    let Some(sig1) = helper_signature(&task.signature, &step1_name) else {
        return Vec::new();
    };
    let Some(sig2) = chained_signature(&task.signature, contract, &step2_name, Some(ret), 0, ret)
    else {
        return Vec::new();
    };
    let sentinel_text = sentinel.to_string();
    vec![
        MicroStep {
            name: step1_name,
            signature: sig1,
            spec: format!(
                "Guard group 1 transitions.\n{}",
                rules_text(first, &sentinel_text, None)
            ),
        },
        MicroStep {
            name: step2_name,
            signature: sig2,
            spec: format!(
                "Guard group 2 transitions with previous result fallback.\n{}",
                rules_text(second, &fallback, Some(sentinel))
            ),
        },
    ]
}
