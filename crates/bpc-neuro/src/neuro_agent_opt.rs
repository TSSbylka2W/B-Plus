use crate::verify_pool_types::{REWARD_SUCCESS_MILLI, Reward};
use bpc_vault::OPTIMIZATION_FORMULAS;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CodeMetrics {
    pub cost: i64,
    pub branches: i64,
    pub divisions: i64,
    pub allocations: i64,
    pub loops: i64,
    pub masks: i64,
    pub lines: i64,
}

fn count(text: &str, needle: &str) -> i64 {
    i64::try_from(text.matches(needle).count()).unwrap_or(i64::MAX)
}

pub fn metrics(source: &str) -> CodeMetrics {
    let branches = count(source, "if ")
        .saturating_add(count(source, "match "))
        .saturating_add(count(source, " when "));
    let loops = count(source, "while ").saturating_add(count(source, "for "));
    let divisions = count(source, " / ")
        .saturating_add(count(source, " % "))
        .saturating_add(count(source, " /= "))
        .saturating_add(count(source, " %= "));
    let allocations = count(source, "mem_alloc(")
        .saturating_add(count(source, "str_concat("))
        .saturating_add(count(source, "vec!("))
        .saturating_add(count(source, "Vec::new"))
        .saturating_add(count(source, "String::new"))
        .saturating_add(count(source, "Box::new"));
    let masks = count(source, " & ")
        .saturating_add(count(source, " << "))
        .saturating_add(count(source, " >> "));
    let lines = i64::try_from(source.lines().count()).unwrap_or(i64::MAX);
    let cost = branches
        .saturating_mul(24)
        .saturating_add(divisions.saturating_mul(18))
        .saturating_add(allocations.saturating_mul(32))
        .saturating_add(loops.saturating_mul(8))
        .saturating_add(lines);
    CodeMetrics {
        cost,
        branches,
        divisions,
        allocations,
        loops,
        masks,
        lines,
    }
}

pub fn estimate_cost(source: &str) -> i64 {
    metrics(source).cost
}

pub fn bottlenecks(source: &str) -> Vec<String> {
    let m = metrics(source);
    let mut out = Vec::new();
    if m.branches > 0 {
        out.push("excess_branches".to_owned());
    }
    if m.divisions > 0 {
        out.push("heavy_arithmetic".to_owned());
    }
    if m.allocations > 0 {
        out.push("allocations".to_owned());
    }
    if m.loops > 0 {
        out.push("unaligned_loops".to_owned());
    }
    if out.is_empty() {
        out.push("generic".to_owned());
    }
    out
}

fn preferred(bottleneck: &str) -> &'static [&'static str] {
    match bottleneck {
        "excess_branches" => &["opt-branch-to-math", "opt-lut-synth"],
        "heavy_arithmetic" => &[
            "opt-granlund-div",
            "opt-interval-knownbits",
            "opt-bit-packing",
        ],
        "allocations" => &["opt-memory-pack", "opt-polyhedral-nd"],
        "unaligned_loops" => &["opt-polyhedral-nd", "opt-swar-simd"],
        _ => &["opt-bit-packing", "opt-memory-pack"],
    }
}

fn present_in_context(id: &str, context: &str) -> bool {
    if context.contains(id) {
        return true;
    }
    let Some(formula) = OPTIMIZATION_FORMULAS.iter().find(|item| item.id == id) else {
        return false;
    };
    context
        .to_ascii_lowercase()
        .contains(&formula.title.to_ascii_lowercase())
}

fn push_unique(out: &mut Vec<String>, id: String) {
    if !out.iter().any(|item| item == &id) {
        out.push(id);
    }
}

pub fn select_formulas(source_bottlenecks: &[String], vault_context: &str) -> Vec<String> {
    let mut out = Vec::new();
    for bottleneck in source_bottlenecks {
        for &id in preferred(bottleneck) {
            if present_in_context(id, vault_context) {
                push_unique(&mut out, id.to_owned());
            }
        }
    }
    if out.is_empty() {
        for formula in &OPTIMIZATION_FORMULAS {
            if present_in_context(formula.id, vault_context) {
                push_unique(&mut out, formula.id.to_owned());
            }
        }
    }
    for bottleneck in source_bottlenecks {
        for &id in preferred(bottleneck) {
            if out.len() < 4 {
                push_unique(&mut out, id.to_owned());
            }
        }
    }
    out.truncate(6);
    out
}

pub fn planned_formulas(source: &str, vault_context: &str) -> Vec<String> {
    select_formulas(&bottlenecks(source), vault_context)
}

fn leading_whitespace(line: &str) -> &str {
    let end = line
        .char_indices()
        .find(|(_, ch)| !ch.is_whitespace())
        .map_or(line.len(), |(index, _)| index);
    line.get(..end).unwrap_or("")
}

fn rewrite_bool_returns(lines: &[String]) -> (Vec<String>, bool) {
    let mut out = Vec::with_capacity(lines.len());
    let mut changed = false;
    let mut index = 0_usize;
    while index < lines.len() {
        if index + 3 < lines.len() {
            let header = lines[index].trim();
            let first = lines[index + 1].trim();
            let close = lines[index + 2].trim();
            let tail = lines[index + 3].trim();
            if header.starts_with("if ") && header.ends_with('{') && close == "}" {
                let condition = header[3..header.len() - 1].trim();
                if first == "return true" && tail == "return false" {
                    let indent = leading_whitespace(&lines[index]);
                    out.push(format!("{indent}return {condition}"));
                    index += 4;
                    changed = true;
                    continue;
                }
                if first == "return false" && tail == "return true" {
                    let indent = leading_whitespace(&lines[index]);
                    out.push(format!("{indent}return !({condition})"));
                    index += 4;
                    changed = true;
                    continue;
                }
            }
        }
        out.push(lines[index].clone());
        index += 1;
    }
    (out, changed)
}

fn rewrite_parity(source: &str) -> (String, bool) {
    let mut changed = false;
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        let next = line
            .replace(" % 2 == 0", " & 1 == 0")
            .replace(" % 2 != 0", " & 1 != 0");
        if next != line {
            changed = true;
        }
        out.push_str(&next);
        out.push('\n');
    }
    if source.is_empty() || !source.ends_with('\n') {
        out.pop();
    }
    (out, changed)
}

pub fn optimize_source(source: &str) -> (String, Vec<String>) {
    let (mut current, parity_changed) = rewrite_parity(source);
    let mut applied = Vec::new();
    if parity_changed {
        applied.push("swar-bit-mask".to_owned());
    }
    for _ in 0..3 {
        let lines: Vec<String> = current.lines().map(str::to_owned).collect();
        let (rewritten, changed) = rewrite_bool_returns(&lines);
        if !changed {
            break;
        }
        current = rewritten.join("\n");
        if source.ends_with('\n') || current.ends_with('\n') {
            current.push('\n');
        }
        if !applied.iter().any(|item| item == "branch-to-math") {
            applied.push("branch-to-math".to_owned());
        }
    }
    (current, applied)
}

pub fn optimization_hits(before: &str, after: &str) -> Vec<String> {
    let old = metrics(before);
    let new = metrics(after);
    let mut out = Vec::new();
    if new.branches < old.branches {
        out.push("opt-branch-to-math".to_owned());
    }
    if new.divisions < old.divisions {
        out.push("opt-granlund-div".to_owned());
    }
    if new.allocations < old.allocations {
        out.push("opt-memory-pack".to_owned());
    }
    if new.masks > old.masks && new.cost <= old.cost {
        out.push("opt-swar-simd".to_owned());
        out.push("opt-bit-packing".to_owned());
    }
    if new.cost < old.cost && out.is_empty() {
        out.push("opt-interval-knownbits".to_owned());
    }
    if after != before && new.cost < old.cost && out.len() < 3 {
        out.push("opt-lut-synth".to_owned());
    }
    out
}

pub fn efficiency_reward(
    reward: Reward,
    optimize: bool,
    baseline: Option<&str>,
    source: &str,
) -> Reward {
    if !optimize || !reward.passed {
        return reward;
    }
    let Some(before) = baseline else {
        return reward;
    };
    if !crate::neuro_agent_opt_laws::boundary_equivalence(before, source) {
        return reward;
    }
    let old = metrics(before);
    let new = metrics(source);
    let saved = old.cost.saturating_sub(new.cost).max(0);
    let branch_gain = old.branches.saturating_sub(new.branches).max(0);
    let div_gain = old.divisions.saturating_sub(new.divisions).max(0);
    let alloc_gain = old.allocations.saturating_sub(new.allocations).max(0);
    let mask_gain = new.masks.saturating_sub(old.masks).max(0);
    if saved == 0 && branch_gain == 0 && div_gain == 0 && alloc_gain == 0 && mask_gain == 0 {
        return reward;
    }
    let bonus = 50_i32
        .saturating_add(i32::try_from(saved.saturating_mul(4)).unwrap_or(0))
        .saturating_add(i32::try_from(branch_gain.saturating_mul(600)).unwrap_or(0))
        .saturating_add(i32::try_from(div_gain.saturating_mul(300)).unwrap_or(0))
        .saturating_add(i32::try_from(alloc_gain.saturating_mul(400)).unwrap_or(0))
        .saturating_add(i32::try_from(mask_gain.saturating_mul(60)).unwrap_or(0))
        .clamp(50, 1500);
    let mut adjusted = reward;
    adjusted.value_milli = REWARD_SUCCESS_MILLI.saturating_add(bonus);
    adjusted
}

#[cfg(test)]
#[path = "neuro_agent_opt_tests.rs"]
mod tests;
