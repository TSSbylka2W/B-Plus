use crate::decoder_guard::{Contract, parse_contract};
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_common::{default_literal_rust, header_line};
use crate::neuro_agent_plan::TaskPlan;
use crate::verify_pool_types::CodeLanguage;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Constraints {
    bits: u8,
}

impl Constraints {
    const SORTED: u8 = 1 << 0;
    const EMPTY: u8 = 1 << 1;
    const INVALID: u8 = 1 << 2;
    const SUM: u8 = 1 << 3;
    const COUNT: u8 = 1 << 4;
    const MAX: u8 = 1 << 5;
    const MIN: u8 = 1 << 6;

    fn has(self, flag: u8) -> bool {
        self.bits & flag != 0
    }

    fn set(&mut self, flag: u8, value: bool) {
        if value {
            self.bits |= flag;
        } else {
            self.bits &= !flag;
        }
    }

    pub fn sorted(self) -> bool {
        self.has(Self::SORTED)
    }

    pub fn empty(self) -> bool {
        self.has(Self::EMPTY)
    }

    pub fn invalid(self) -> bool {
        self.has(Self::INVALID)
    }

    pub fn sum(self) -> bool {
        self.has(Self::SUM)
    }

    pub fn count(self) -> bool {
        self.has(Self::COUNT)
    }

    pub fn max(self) -> bool {
        self.has(Self::MAX)
    }

    pub fn min(self) -> bool {
        self.has(Self::MIN)
    }
}

fn has_any(lower: &str, words: &[&str]) -> bool {
    words.iter().any(|word| lower.contains(word))
}

fn has_token_prefix(lower: &str, words: &[&str]) -> bool {
    lower
        .split(|ch: char| !ch.is_alphanumeric())
        .any(|token| words.iter().any(|word| token.starts_with(word)))
}

pub fn extract(text: &str) -> Constraints {
    let lower = text.to_lowercase();
    let mut constraints = Constraints::default();
    constraints.set(
        Constraints::SORTED,
        has_any(
            &lower,
            &[
                "sorted",
                "order",
                "binary search",
                "lower bound",
                "upper bound",
                "отсортир",
            ],
        ),
    );
    constraints.set(Constraints::EMPTY, has_any(&lower, &["empty", "пуст"]));
    constraints.set(
        Constraints::INVALID,
        has_any(
            &lower,
            &[
                "invalid",
                "overflow",
                "out of bounds",
                "некоррект",
                "переполн",
            ],
        ),
    );
    constraints.set(
        Constraints::SUM,
        has_any(&lower, &["sum", "total", "сумм", "накоп"]),
    );
    constraints.set(
        Constraints::COUNT,
        has_any(&lower, &["count", "число", "количеств"]),
    );
    constraints.set(
        Constraints::MAX,
        has_token_prefix(&lower, &["max", "greatest", "largest", "наибольш"]),
    );
    constraints.set(
        Constraints::MIN,
        has_token_prefix(&lower, &["min", "smallest", "least", "наименьш"]),
    );
    constraints
}

fn numeric(ty: &str) -> bool {
    matches!(
        ty.trim(),
        "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64" | "usize"
    )
}

fn slice_param(contract: &Contract) -> Option<(&str, &str)> {
    contract.params.iter().find_map(|(name, ty)| {
        let trimmed = ty.trim();
        let inner = trimmed.strip_prefix("&[")?.strip_suffix(']')?;
        numeric(inner).then_some((name.as_str(), inner))
    })
}

fn scalar_target<'a>(contract: &'a Contract, skip: &str) -> Option<&'a str> {
    contract
        .params
        .iter()
        .find(|(name, ty)| name != skip && numeric(ty))
        .map(|(name, _)| name.as_str())
}

fn function_source(task: &AgentTask, body: &str) -> String {
    let header = header_line(task);
    format!("{header} {{\n{body}}}\n")
}

fn sum_body(param: &str, return_type: &str) -> String {
    format!(
        "    let mut total: {return_type} = 0;\n    for item in {param} {{\n        total += *item as {return_type};\n    }}\n    total\n"
    )
}

fn count_body(param: &str, return_type: &str) -> String {
    let tail = if return_type == "usize" {
        "count".to_owned()
    } else {
        format!("count as {return_type}")
    };
    format!(
        "    let mut count: usize = 0;\n    for _ in {param} {{\n        count += 1;\n    }}\n    {tail}\n"
    )
}

fn sorted_body(param: &str, target: &str, return_type: &str) -> String {
    let tail = if return_type == "usize" {
        "lo".to_owned()
    } else {
        format!("lo as {return_type}")
    };
    format!(
        "    let mut lo: usize = 0;\n    let mut hi: usize = {param}.len();\n    while lo < hi {{\n        let mid = lo + (hi - lo) / 2;\n        if ({param}[mid] as i64) < ({target} as i64) {{\n            lo = mid + 1;\n        }} else {{\n            hi = mid;\n        }}\n    }}\n    {tail}\n"
    )
}

fn extremum_body(param: &str, return_type: &str, max: bool) -> String {
    let seed = if max { "i64::MIN" } else { "i64::MAX" };
    let op = if max { ">" } else { "<" };
    format!(
        "    let mut best: i64 = {seed};\n    for item in {param} {{\n        let value = *item as i64;\n        if value {op} best {{\n            best = value;\n        }}\n    }}\n    best as {return_type}\n"
    )
}

fn empty_param_name(contract: &Contract) -> Option<&str> {
    contract.params.iter().find_map(|(name, ty)| {
        let trimmed = ty.trim();
        let collection = trimmed.starts_with("&[")
            || trimmed.starts_with("Vec<")
            || trimmed.starts_with("vec<")
            || matches!(trimmed, "&str" | "str" | "String");
        collection.then_some(name.as_str())
    })
}

pub fn constraint_candidates(task: &AgentTask, _plan: &TaskPlan, text: &str) -> Vec<String> {
    if task.language != CodeLanguage::Rust {
        return Vec::new();
    }
    let hints = extract(text);
    let contract = parse_contract(&task.signature);
    let mut sources =
        crate::neuro_agent_constraints_ir::semantic_candidates(task, &contract, hints, text);
    if !hints.sorted() && !hints.sum() && !hints.count() && !hints.max() && !hints.min() {
        return sources;
    }
    let return_type = contract.return_type.trim();
    let Some((param, _)) = slice_param(&contract) else {
        return sources;
    };
    let mut bodies = Vec::new();
    if hints.sum() && numeric(return_type) {
        bodies.push(sum_body(param, return_type));
    }
    if hints.count() && numeric(return_type) {
        bodies.push(count_body(param, return_type));
    }
    if hints.max() && numeric(return_type) && scalar_target(&contract, param).is_none() {
        bodies.push(extremum_body(param, return_type, true));
    }
    if hints.min() && numeric(return_type) && scalar_target(&contract, param).is_none() {
        bodies.push(extremum_body(param, return_type, false));
    }
    if hints.sorted()
        && numeric(return_type)
        && let Some(target) = scalar_target(&contract, param)
    {
        bodies.push(sorted_body(param, target, return_type));
    }
    sources.extend(bodies.into_iter().map(|body| function_source(task, &body)));
    sources
}

fn invalid_literal(return_type: &str) -> String {
    let trimmed = return_type.trim();
    if trimmed.starts_with("Option<") {
        return "None".to_owned();
    }
    if let Some(rest) = trimmed.strip_prefix("Result<") {
        if let Some(inner) = rest.strip_suffix('>')
            && let Some((_, err)) = inner.split_once(',')
        {
            return format!("Err({})", default_literal_rust(err.trim()));
        }
        return "Err(0)".to_owned();
    }
    default_literal_rust(trimmed)
}

fn insert_guard(source: &str, guard: &str) -> Option<String> {
    let open = source.find(" {\n")?.saturating_add(3);
    let mut out = String::with_capacity(source.len().saturating_add(guard.len()));
    out.push_str(source.get(..open).unwrap_or(""));
    out.push_str(guard);
    out.push_str(source.get(open..).unwrap_or(""));
    Some(out)
}

pub fn empty_guarded(task: &AgentTask, source: &str) -> Option<String> {
    if task.language != CodeLanguage::Rust || source.contains(".is_empty()") {
        return None;
    }
    let contract = parse_contract(&task.signature);
    let param = empty_param_name(&contract)?;
    let default = invalid_literal(&contract.return_type);
    let guard = format!("    if {param}.is_empty() {{\n        return {default};\n    }}\n");
    insert_guard(source, &guard)
}

pub fn bounds_guarded(task: &AgentTask, source: &str) -> Option<String> {
    if task.language != CodeLanguage::Rust {
        return None;
    }
    let contract = parse_contract(&task.signature);
    let return_type = contract.return_type.trim();
    if !return_type.starts_with("Option<") && !return_type.starts_with("Result<") {
        return None;
    }
    let (slice, _) = slice_param(&contract)?;
    let scalar = scalar_target(&contract, slice)?;
    if source.contains(&format!("({scalar} as usize) >= {slice}.len()")) {
        return None;
    }
    let invalid = invalid_literal(return_type);
    let guard = format!(
        "    if ({scalar} as usize) >= {slice}.len() {{\n        return {invalid};\n    }}\n"
    );
    insert_guard(source, &guard)
}

#[cfg(test)]
mod tests {
    use super::{bounds_guarded, empty_guarded, extract};
    use crate::neuro_agent::AgentTask;
    use crate::neuro_agent_plan::plan_task;
    use crate::verify_pool_types::CodeLanguage;

    #[test]
    fn extracts_generic_constraints_from_english_and_russian() {
        let hints = extract("sorted values, empty input returns invalid, sum all");
        assert!(hints.sorted() && hints.empty() && hints.invalid() && hints.sum());
        let ru = extract("отсортированный массив, суммировать");
        assert!(ru.sorted() && ru.sum());
    }

    #[test]
    fn builds_sum_and_binary_search_candidates_from_constraints() {
        let task = AgentTask::new(
            CodeLanguage::Rust,
            "src/sorted.rs",
            "pub fn locate(values: &[i64], target: i64) -> usize",
        )
        .with_spec("sorted values binary search, empty input returns 0");
        let plan = plan_task(&task, "");
        let sources =
            super::constraint_candidates(&task, &plan, task.task.as_deref().unwrap_or(""));
        assert!(
            sources.iter().any(|item| item.contains("while lo < hi")),
            "{sources:?}"
        );
        let guessed = sources.first().map_or("", String::as_str);
        let guarded = empty_guarded(&task, guessed).unwrap_or_default();
        assert!(guarded.contains("values.is_empty()"), "{guarded}");
    }

    #[test]
    fn guards_invalid_bounds_and_empty_result_inputs() {
        let bounds = AgentTask::new(
            CodeLanguage::Rust,
            "src/bounds.rs",
            "pub fn find_at(values: &[u8], index: usize) -> Option<u8>",
        );
        let body = "pub fn find_at(values: &[u8], index: usize) -> Option<u8> {\n    values.get(index).copied()\n}\n";
        let guarded = bounds_guarded(&bounds, body).unwrap_or_default();
        assert!(guarded.contains("return None;"), "{guarded}");
        let parse = AgentTask::new(
            CodeLanguage::Rust,
            "src/parse.rs",
            "pub fn parse(input: &str) -> Result<i64, i64>",
        );
        let source = "pub fn parse(input: &str) -> Result<i64, i64> {\n    Ok(1)\n}\n";
        let empty = empty_guarded(&parse, source).unwrap_or_default();
        assert!(empty.contains("return Err(0);"), "{empty}");
    }
}
