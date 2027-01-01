use crate::decoder_guard::parse_contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_numbers::marker_numbers;
use crate::neuro_agent_plan_intent::has_any;
use crate::verify_pool_types::CodeLanguage;

pub struct ConditionInput<'a> {
    pub lower: &'a str,
    pub params: &'a [(String, String)],
    pub threshold: i64,
    pub threshold_explicit: bool,
    pub bound_expr: &'a str,
    pub low_expr: &'a str,
    pub high_expr: &'a str,
    pub loop_expr: Option<&'a str>,
}

pub fn array_fixed_length(ty: &str) -> Option<i64> {
    let trimmed = ty.trim();
    let open = trimmed.find('[')?;
    let close = trimmed.get(open..)?.find(']')? + open;
    let inside = trimmed.get(open + 1..close)?.trim();
    let digits = if let Some((_, after)) = inside.split_once(';') {
        after.trim()
    } else {
        inside
    };
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    digits.parse::<i64>().ok().filter(|value| *value > 0)
}

fn push_unique(out: &mut Vec<String>, condition: String) {
    if !out.iter().any(|item| item == &condition) {
        out.push(condition);
    }
}

fn push_sign_conditions(out: &mut Vec<String>, lower: &str, primary: &str) {
    let negative = has_any(
        lower,
        &[
            "negative",
            "отрицат",
            "< 0",
            "<0",
            "below zero",
            "less than zero",
            "меньше 0",
            "меньше нуля",
        ],
    );
    if negative {
        push_unique(out, format!("if {primary} < 0"));
    }
    let zero = has_any(
        lower,
        &[
            "zero",
            "ноль",
            "нул",
            "== 0",
            "==0",
            "equals 0",
            "equal 0",
            "is 0",
            "равно 0",
        ],
    );
    if zero {
        push_unique(out, format!("if {primary} == 0"));
    }
    let positive = has_any(
        lower,
        &[
            "positive",
            "положит",
            "> 0",
            ">0",
            "above zero",
            "greater than zero",
        ],
    );
    if positive {
        push_unique(out, format!("if {primary} > 0"));
    }
    if has_any(lower, &["even", "чёт", "чет "]) {
        push_unique(out, format!("if {primary} % 2 == 0"));
    }
    if has_any(lower, &["odd", "нечёт", "нечет"]) {
        push_unique(out, format!("if {primary} % 2 != 0"));
    }
}

fn push_range_conditions(
    out: &mut Vec<String>,
    input: &ConditionInput<'_>,
    primary: &str,
    second: &str,
) {
    let lower = input.lower;
    let threshold_mentioned =
        has_any(
            lower,
            &[
                "threshold",
                "порог",
                "less than",
                "below",
                "under",
                "smaller than",
                "меньше",
                "ниже",
            ],
        ) || (input.threshold_explicit && input.threshold != 0 && lower.contains('<'));
    if threshold_mentioned {
        let condition = format!("if {primary} < {}", input.bound_expr);
        if input.bound_expr != "0" {
            push_unique(out, condition);
        }
    }
    let greater_mentioned =
        has_any(
            lower,
            &["greater than", "larger than", "above", "больше", "выше"],
        ) || (input.threshold_explicit && input.threshold != 0 && lower.contains('>'));
    if greater_mentioned {
        let condition = format!("if {primary} > {}", input.bound_expr);
        if input.bound_expr != "0" {
            push_unique(out, condition);
        }
    }
    let clamp_hint = has_any(lower, &["clamp", "between", "range", "огранич", "диапазон"]);
    if clamp_hint {
        push_unique(out, format!("if {primary} < {}", input.low_expr));
        push_unique(out, format!("if {primary} > {}", input.high_expr));
    }
    if !clamp_hint && has_any(lower, &["maximum", " max", "larger", "максим"]) {
        push_unique(out, format!("if {second} > {primary}"));
    }
    if !clamp_hint && has_any(lower, &["minimum", " min", "smaller", "минимум"]) {
        push_unique(out, format!("if {second} < {primary}"));
    }
}

pub fn condition_hints(input: &ConditionInput<'_>) -> Vec<String> {
    let primary = input
        .params
        .first()
        .map_or("value_0", |(name, _)| name.as_str());
    let second = input
        .params
        .get(1)
        .map_or("right_value", |(name, _)| name.as_str());
    let mut out = Vec::new();
    push_sign_conditions(&mut out, input.lower, primary);
    push_range_conditions(&mut out, input, primary, second);
    if let Some(bound) = input.loop_expr {
        push_unique(&mut out, format!("for index in 0..{bound}"));
    }
    out
}

pub fn find_rounds(text: &str) -> Option<i64> {
    let lower = text.to_lowercase();
    marker_numbers(
        &lower,
        &[
            "rounds",
            "round",
            "repeat",
            "times",
            "iterations",
            "итерац",
            "цикл",
            "=",
        ],
    )
    .into_iter()
    .find(|value| *value > 0)
}

pub fn edge_hints(lower: &str) -> Vec<String> {
    let mut out = Vec::new();
    if has_any(lower, &["negative", "отрицат"]) {
        out.push("negative_values".to_owned());
    }
    if has_any(lower, &["zero", "ноль", "нул"]) {
        out.push("zero_boundary".to_owned());
    }
    if has_any(lower, &["empty", "пуст"]) {
        out.push("empty_input".to_owned());
    }
    if has_any(lower, &["overflow", "переполн", "safe", "безопас"]) {
        out.push("overflow_guard".to_owned());
    }
    if has_any(lower, &["else", "иначе"]) {
        out.push("strict_no_else".to_owned());
    }
    if out.is_empty() {
        out.push("normal_input".to_owned());
    }
    out
}

pub fn build_vault_query(task: &AgentTask) -> String {
    let contract = parse_contract(&task.signature);
    let description = task.task.as_deref().unwrap_or("");
    let language_words = match task.language {
        CodeLanguage::BPlus => "bplus strict if when const let return for while E0",
        CodeLanguage::Rust => "rust pub fn if match const let clippy rule",
    };
    let params: Vec<String> = contract
        .params
        .iter()
        .map(|(name, ty)| format!("{name}:{ty}"))
        .collect();
    format!(
        "{} {} {} {} {} signature structure neighbor rule",
        contract.name,
        params.join(" "),
        task.target_file,
        description,
        language_words
    )
    .chars()
    .take(512)
    .collect()
}
