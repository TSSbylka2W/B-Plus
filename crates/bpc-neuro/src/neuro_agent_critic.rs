use crate::neuro_agent_plan::TaskPlan;
use crate::verify_pool_types::{Reward, VerifyDiagnostic, diagnostic_item};

fn line_span(source: &str, line: usize) -> (u32, u32) {
    let mut offset = 0_usize;
    for (index, text) in source.lines().enumerate() {
        let end = offset.saturating_add(text.len());
        if index == line {
            return (
                u32::try_from(offset).unwrap_or(u32::MAX),
                u32::try_from(end).unwrap_or(u32::MAX),
            );
        }
        offset = end.saturating_add(1);
    }
    (0, 0)
}

fn function_lines(source: &str) -> Vec<(String, usize, usize)> {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = Vec::new();
    let mut depth = 0_i64;
    let mut active: Option<(String, usize, i64)> = None;
    for (index, line) in lines.iter().enumerate() {
        if active.is_none()
            && let Some(fn_pos) = line.find("fn ")
        {
            let rest = line.get(fn_pos.saturating_add(3)..).unwrap_or("");
            let name: String = rest
                .trim_start()
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                .collect();
            if !name.is_empty() {
                active = Some((name, index, depth));
            }
        }
        let opens = i64::try_from(line.matches('{').count()).unwrap_or(0);
        let closes = i64::try_from(line.matches('}').count()).unwrap_or(0);
        depth = depth.saturating_add(opens).saturating_sub(closes);
        if let Some((name, start, base)) = active.as_ref()
            && depth <= *base
            && line.contains('}')
            && index >= *start
        {
            out.push((name.clone(), *start, index));
            active = None;
        }
    }
    if let Some((name, start, _)) = active {
        out.push((name, start, lines.len().saturating_sub(1)));
    }
    out
}

fn has_allocation(source: &str) -> Option<&'static str> {
    const MARKERS: [&str; 6] = [
        "mem_alloc(",
        "vec![",
        "Vec::new",
        "Box::new",
        "String::new",
        "to_vec(",
    ];
    MARKERS
        .iter()
        .find(|marker| source.contains(**marker))
        .copied()
}

fn scalar_return(return_type: &str) -> bool {
    matches!(
        return_type.trim(),
        "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64" | "usize" | "bool"
    )
}

fn nested_loop(source: &str) -> bool {
    let mut depth = 0_i64;
    let mut loops: Vec<i64> = Vec::new();
    for line in source.lines() {
        let opens = i64::try_from(line.matches('{').count()).unwrap_or(0);
        let closes = i64::try_from(line.matches('}').count()).unwrap_or(0);
        let has_loop = line.contains("for ") || line.contains("while ");
        while loops.last().is_some_and(|base| depth <= *base) {
            loops.pop();
        }
        if has_loop {
            if !loops.is_empty() {
                return true;
            }
            loops.push(depth);
        }
        depth = depth.saturating_add(opens).saturating_sub(closes);
    }
    false
}

fn duplicate_functions(functions: &[(String, usize, usize)]) -> Vec<String> {
    let mut names: Vec<&str> = functions.iter().map(|(name, _, _)| name.as_str()).collect();
    names.sort_unstable();
    let mut out = Vec::new();
    for pair in names.windows(2) {
        if pair[0] == pair[1] && !out.iter().any(|item| item == pair[0]) {
            out.push(pair[0].to_owned());
        }
    }
    out
}

pub fn architecture_check(plan: &TaskPlan, source: &str) -> Vec<VerifyDiagnostic> {
    let mut out = Vec::new();
    let total_lines = source.lines().count();
    let len = u32::try_from(source.len()).unwrap_or(u32::MAX);
    if total_lines > crate::project_dag::MAX_FILE_LINES {
        out.push(diagnostic_item(
            "E-ARCH-FILE",
            &format!(
                "file has {total_lines} lines; limit is {}",
                crate::project_dag::MAX_FILE_LINES
            ),
            0,
            len.min(1),
            false,
        ));
    }
    let functions = function_lines(source);
    for (name, start, end) in &functions {
        let count = end.saturating_sub(*start).saturating_add(1);
        if count > crate::project_dag::MAX_FUNCTION_LINES {
            let (span_start, span_end) = line_span(source, *start);
            out.push(diagnostic_item(
                "E-ARCH-FN",
                &format!(
                    "function {name} has {count} lines; limit is {}",
                    crate::project_dag::MAX_FUNCTION_LINES
                ),
                span_start,
                span_end,
                false,
            ));
        }
    }
    for name in duplicate_functions(&functions) {
        out.push(diagnostic_item(
            "E-ARCH-API",
            &format!("duplicate function {name} in module"),
            0,
            1,
            false,
        ));
    }
    if scalar_return(&plan.return_type)
        && let Some(marker) = has_allocation(source)
    {
        out.push(diagnostic_item(
            "E-ARCH-ALLOC",
            &format!("unnecessary allocation `{marker}` for scalar result"),
            0,
            1,
            false,
        ));
    }
    if nested_loop(source) {
        out.push(diagnostic_item(
            "E-ARCH-COMPLEXITY",
            "nested loop is O(N^2); expected linear accumulation",
            0,
            1,
            false,
        ));
    } else if !plan.requires.require_loop
        && !plan.ir.looped
        && plan.ir.explicit_rules == 0
        && (source.contains("for ") || source.contains("while "))
    {
        out.push(diagnostic_item(
            "E-ARCH-COMPLEXITY",
            "loop used where closed-form O(1) computation is expected",
            0,
            1,
            false,
        ));
    }
    out
}

pub fn architectural_gate(plan: &TaskPlan, source: &str, reward: &Reward) -> Reward {
    if !reward.passed {
        return reward.clone();
    }
    let diagnostics = architecture_check(plan, source);
    if diagnostics.is_empty() {
        return reward.clone();
    }
    let mut gated = Reward::from_diagnostics(diagnostics).with_dense(source, plan.language);
    gated.passed = false;
    gated
}
