use crate::bottom_up_sigs::{chained_signature, helper_signature, replace_return};
use crate::decoder_guard::{Contract, parse_contract};
use crate::neuro_agent::AgentTask;
use crate::verify_pool_types::CodeLanguage;

pub const MICRO_MIN_LINES: usize = 15;
pub const MICRO_MAX_LINES: usize = 35;
const MIN_CLAUSE_CHARS: usize = 12;
const MAX_MICRO_STEPS: usize = 4;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MicroStep {
    pub name: String,
    pub signature: String,
    pub spec: String,
}

pub fn scalar_type(ty: &str) -> bool {
    matches!(
        ty.trim(),
        "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64" | "usize" | "bool"
    )
}

fn slice_inner(ty: &str) -> Option<&str> {
    let clean = ty.trim();
    for prefix in ["&mut [", "&[", "["] {
        if let Some(rest) = clean.strip_prefix(prefix) {
            let inner = rest.split([']', ';']).next()?;
            if scalar_type(inner) {
                return Some(inner);
            }
        }
    }
    None
}

pub fn is_slice_type(ty: &str) -> bool {
    slice_inner(ty).is_some()
}

fn supported_param(ty: &str, allow_slice: bool) -> bool {
    scalar_type(ty) || (allow_slice && is_slice_type(ty))
}

fn supported_return(ty: &str) -> bool {
    scalar_type(ty)
        || ty
            .trim()
            .strip_prefix("Option<")
            .and_then(|rest| rest.strip_suffix('>'))
            .is_some_and(|inner| scalar_type(inner) || is_slice_type(inner))
}

fn simple_contract(task: &AgentTask, contract: &Contract) -> bool {
    if contract.name.is_empty() || contract.params.is_empty() {
        return false;
    }
    let allow_slice = task.language == CodeLanguage::Rust;
    if !contract
        .params
        .iter()
        .all(|(name, ty)| !name.is_empty() && supported_param(ty, allow_slice))
    {
        return false;
    }
    supported_return(&contract.return_type)
}

fn has_slice(contract: &Contract) -> bool {
    contract.params.iter().any(|(_, ty)| is_slice_type(ty))
}

fn split_clauses(spec: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in spec.chars() {
        if matches!(ch, '.' | ';' | '!' | '\n') {
            let trimmed = current.trim();
            if trimmed.len() >= MIN_CLAUSE_CHARS {
                out.push(trimmed.to_owned());
            }
            current.clear();
        } else {
            current.push(ch);
        }
    }
    let tail = current.trim();
    if tail.len() >= MIN_CLAUSE_CHARS {
        out.push(tail.to_owned());
    }
    out
}

fn push_step(out: &mut Vec<MicroStep>, signature: Option<String>, spec: String) {
    let Some(signature) = signature else {
        return;
    };
    let name = parse_contract(&signature).name;
    if name.is_empty() {
        return;
    }
    out.push(MicroStep { name, signature, spec });
}

fn slice_steps(
    task: &AgentTask,
    contract: &Contract,
    clauses: &[String],
    spec: &str,
) -> Vec<MicroStep> {
    let validate = clauses
        .first()
        .cloned()
        .unwrap_or_else(|| spec.to_owned());
    let core = clauses
        .get(1)
        .or_else(|| clauses.last())
        .cloned()
        .unwrap_or_else(|| spec.to_owned());
    let finalize = clauses
        .last()
        .cloned()
        .unwrap_or_else(|| spec.to_owned());
    let ret = contract.return_type.trim();
    let guard_name = format!("{}_step1", contract.name);
    let chain_name = format!("{}_step2", contract.name);
    let pack_name = format!("{}_step3", contract.name);
    let mut steps = Vec::new();
    let first = helper_signature(&task.signature, &guard_name).map(|base| replace_return(&base, "bool"));
    push_step(
        &mut steps,
        first,
        format!("{validate}. Validate bounds and lengths before the loop; return true only for valid inputs."),
    );
    let second = chained_signature(&task.signature, contract, &chain_name, Some("bool"), 0, ret);
    push_step(
        &mut steps,
        second,
        format!("{core}. Consume previous validation result and original parameters; use every parameter."),
    );
    let third = chained_signature(&task.signature, contract, &pack_name, Some(ret), 0, ret);
    push_step(
        &mut steps,
        third,
        format!("{finalize}. Consume previous result and original parameters; finalize and pack the result."),
    );
    steps
}

fn scalar_steps(task: &AgentTask, contract: &Contract, clauses: &[String]) -> Vec<MicroStep> {
    let ret = contract.return_type.trim();
    let chain = scalar_type(ret);
    let mut steps = Vec::new();
    for (index, clause) in clauses.iter().take(MAX_MICRO_STEPS).enumerate() {
        let name = format!("{}_step{}", contract.name, index.saturating_add(1));
        let signature = if index == 0 || !chain {
            helper_signature(&task.signature, &name)
        } else {
            chained_signature(&task.signature, contract, &name, Some(ret), 0, ret)
        };
        let spec = if index == 0 {
            clause.clone()
        } else {
            format!("{clause}. Consume previous result `prev` together with every original parameter.")
        };
        push_step(&mut steps, signature, spec);
    }
    if steps.len() < 2 {
        steps.clear();
    }
    steps
}

pub fn plan_micro_steps(task: &AgentTask) -> Vec<MicroStep> {
    if task.seed_source.is_some() {
        return Vec::new();
    }
    let contract = parse_contract(&task.signature);
    if !simple_contract(task, &contract) {
        return Vec::new();
    }
    let spec = task.task.as_deref().unwrap_or("").trim();
    if spec.is_empty() {
        return Vec::new();
    }
    let plan = crate::neuro_agent_plan::plan_task(task, "");
    if plan.ir.explicit_rules > 0 && (plan.requires.require_branch || !plan.conditions.is_empty()) {
        return crate::bottom_up_branch::branch_steps(task, &contract, &plan);
    }
    let clauses = split_clauses(spec);
    if has_slice(&contract) {
        if spec.len() < 40 {
            return Vec::new();
        }
        return slice_steps(task, &contract, &clauses, spec);
    }
    if spec.len() < 80 || clauses.len() < 2 {
        return Vec::new();
    }
    scalar_steps(task, &contract, &clauses)
}

#[cfg(test)]
mod tests {
    use super::{MICRO_MAX_LINES, MICRO_MIN_LINES, plan_micro_steps};
    use crate::neuro_agent::AgentTask;
    use crate::verify_pool_types::CodeLanguage;

    #[test]
    fn plans_two_to_four_scalar_steps_from_long_spec() {
        let task = AgentTask::new(
            CodeLanguage::BPlus,
            "src/frame.bplus",
            "fn frame_parse(header: i64, payload: i64) -> i64",
        )
        .with_spec(
            "Header fields must be split into magic, version and flags. Payload is split into low and high words; checksum nibble combines both parts. Invalid magic, version or length yields -1; otherwise result packs length and flags.",
        );
        let steps = plan_micro_steps(&task);
        assert!((2..=4).contains(&steps.len()), "{}", steps.len());
        assert!(steps[0].signature.contains("frame_parse_step1"));
        assert!(steps[0].signature.contains("header: i64"));
        assert!(steps[0].signature.contains("payload: i64"));
        assert!(steps[1].signature.contains("prev: i64"));
        assert!(steps[1].signature.contains("header: i64"));
        assert!(steps[1].signature.contains("payload: i64"));
        assert!(steps[1].spec.contains("prev"));
        for step in steps.iter().skip(1) {
            assert!(step.signature.contains("header: i64"));
            assert!(step.signature.contains("payload: i64"));
        }
        assert!(MICRO_MIN_LINES <= MICRO_MAX_LINES);
    }

    #[test]
    fn plans_three_roles_for_slice_contracts() {
        let task = AgentTask::new(
            CodeLanguage::Rust,
            "src/conv.rs",
            "pub fn conv(input: &[i64], kernel: &[i64], out: &mut [i64]) -> i64",
        )
        .with_spec(
            "First validate bounds and lengths. Second scan one tile of the kernel; third pack the accumulated result.",
        );
        let steps = plan_micro_steps(&task);
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0].name, "conv_step1");
        assert!(steps[0].signature.ends_with("-> bool"));
        assert!(steps[0].signature.contains("input: &[i64]"));
        assert!(steps[1].signature.contains("prev: bool"));
        assert!(steps[1].signature.contains("input: &[i64]"));
        assert!(steps[1].signature.contains("kernel: &[i64]"));
        assert!(steps[1].signature.contains("out: &mut [i64]"));
        assert!(steps[2].signature.contains("prev: i64"));
        assert!(steps[2].signature.contains("input: &[i64]"));
        assert!(steps[2].signature.contains("kernel: &[i64]"));
        assert!(steps[2].signature.contains("out: &mut [i64]"));
        assert!(steps[2].signature.ends_with("-> i64"));
    }

    #[test]
    fn skips_decomposition_for_short_or_unsupported_tasks() {
        let short = AgentTask::new(
            CodeLanguage::Rust,
            "src/add.rs",
            "pub fn add(left: i64, right: i64) -> i64",
        )
        .with_spec("Add two numbers.");
        assert!(plan_micro_steps(&short).is_empty());
        let complex = AgentTask::new(
            CodeLanguage::Rust,
            "src/word.rs",
            "pub fn word(input: Vec<i64>) -> i64",
        )
        .with_spec(
            "First pass scans input; second pass accumulates products; third pass clamps result.",
        );
        assert!(plan_micro_steps(&complex).is_empty());
    }
}
