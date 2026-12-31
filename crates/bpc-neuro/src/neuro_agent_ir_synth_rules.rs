use crate::neuro_agent_ir::IrExpr;
use crate::neuro_agent_ir_parse::parse_expr_text;
use crate::neuro_agent_ir_rules::ParsedRules;
use crate::neuro_agent_ir_synth::{
    condition, cut_clause, find_ci, is_ident_char, parse_right, segments, strip_prefix_ci,
    trim_clause,
};

const MUST_PATTERNS: [(&str, &str); 12] = [
    ("must not equal", "=="),
    ("must equal", "!="),
    ("must be less than or equal to", ">"),
    ("must be greater than or equal to", "<"),
    ("must be less than", ">="),
    ("must be greater than", "<="),
    ("must be <=", ">"),
    ("must be >=", "<"),
    ("must be !=", "=="),
    ("must be ==", "!="),
    ("must be <", ">="),
    ("must be >", "<="),
];

fn expr_reads(expr: &IrExpr, known: &[String]) -> bool {
    let mut vars = Vec::new();
    expr.reads(&mut vars);
    vars.iter().all(|name| known.iter().any(|item| item == name))
}

fn lhs_name(text: &str, start: usize, eq: usize) -> String {
    let candidate = text.get(start..eq).unwrap_or("").trim();
    let mut cursor = start;
    while cursor > 0 && matches!(text.as_bytes()[cursor - 1], b' ' | b'\t') {
        cursor = cursor.saturating_sub(1);
    }
    if cursor == 0 || !text.as_bytes()[cursor - 1].is_ascii_alphabetic() {
        return candidate.to_owned();
    }
    let mut word_start = cursor;
    while word_start > 0 && is_ident_char(char::from(text.as_bytes()[word_start - 1])) {
        word_start = word_start.saturating_sub(1);
    }
    let previous = text.get(word_start..cursor).unwrap_or("");
    let lower = previous.to_ascii_lowercase();
    if previous
        .chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_uppercase())
        && !matches!(
            lower.as_str(),
            "let" | "var" | "result" | "otherwise" | "else" | "invalid" | "payload"
        )
    {
        return lower;
    }
    candidate.to_owned()
}

pub fn synth_defs(text: &str, params: &[(String, String)], rules: &mut ParsedRules) {
    let mut known: Vec<String> = params.iter().map(|(name, _)| name.clone()).collect();
    known.extend(rules.lets.iter().map(|(name, _)| name.clone()));
    let lower = text.to_ascii_lowercase();
    let mut cursor = 0_usize;
    while let Some(offset) = lower.get(cursor..).and_then(|rest| rest.find(" = ")) {
        let eq = cursor.saturating_add(offset);
        let bytes = text.as_bytes();
        let mut start = eq;
        while start > 0
            && bytes
                .get(start.saturating_sub(1))
                .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        {
            start = start.saturating_sub(1);
        }
        let name = lhs_name(text, start, eq);
        let previous_ok = start == 0
            || bytes
                .get(start.saturating_sub(1))
                .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b',' | b';' | b':'));
        let rhs_start = eq.saturating_add(3);
        let tail = text.get(rhs_start..).unwrap_or("");
        let rhs = trim_clause(tail.get(..cut_clause(tail)).unwrap_or(tail));
        if previous_ok
            && !name.is_empty()
            && name
                .bytes()
                .all(|byte| is_ident_char(char::from(byte)))
            && !known.iter().any(|item| item == &name)
            && let Some(expr) = parse_expr_text(rhs)
            && expr_reads(&expr, &known)
        {
            rules.lets.push((name.clone(), expr));
            known.push(name);
        }
        cursor = rhs_start;
    }
}

fn parse_operand(text: &str) -> Option<IrExpr> {
    let cleaned = trim_clause(text);
    let expr_text = cleaned
        .rsplit_once(" = ")
        .map_or(cleaned, |(_, value)| value);
    parse_expr_text(trim_clause(expr_text))
}

pub fn synth_must(text: &str, rules: &mut ParsedRules) {
    let mut cursor = 0_usize;
    while let Some(offset) = find_ci(text.get(cursor..).unwrap_or(""), "must") {
        let must = cursor.saturating_add(offset);
        let tail = text.get(must..).unwrap_or("");
        let lower = tail.to_ascii_lowercase();
        let Some((phrase, op)) = MUST_PATTERNS
            .iter()
            .find(|(pattern, _)| lower.starts_with(pattern))
        else {
            cursor = must.saturating_add(4);
            continue;
        };
        let after = tail.get(phrase.len()..).unwrap_or("");
        let Some(right) = parse_right(after) else {
            cursor = must.saturating_add(phrase.len());
            continue;
        };
        let before = text.get(..must).unwrap_or("");
        let segment = segments(before).last().copied().unwrap_or(before);
        let clause = segment.rsplit_once(':').map_or(segment, |(_, value)| value);
        if let Some(left) = parse_operand(clause) {
            let guard = condition(op, left, right);
            rules.guards.push((guard, IrExpr::Int(-1)));
        }
        cursor = must.saturating_add(phrase.len());
    }
}

fn normalize_logic(text: &str) -> String {
    text.replace(" and ", " && ").replace(" or ", " || ")
}

pub fn synth_arrows(text: &str, rules: &mut ParsedRules) {
    for segment in segments(text) {
        let trimmed = segment.trim();
        if let Some(rest) = strip_prefix_ci(trimmed, "if ")
            && let Some((cond_text, value_text)) = rest.split_once("->")
        {
            let cond_norm = normalize_logic(trim_clause(cond_text));
            let value_clean = value_text
                .split_once("otherwise")
                .map_or(value_text, |(left, _)| left);
            if let (Some(cond), Some(value)) =
                (parse_expr_text(&cond_norm), parse_right(value_clean))
                && !rules.guards.iter().any(|(existing, _)| existing == &cond)
            {
                rules.guards.push((cond, value));
            }
        }
        for word in ["otherwise", "else"] {
            if let Some(rest) = strip_prefix_ci(trimmed, word) {
                let rest = rest.trim_start().strip_prefix("->").unwrap_or(rest);
                if let Some(value) = parse_right(rest) {
                    rules.fallback = Some(value);
                }
            }
        }
    }
}

pub fn synth_outside(text: &str, rules: &mut ParsedRules) {
    let mut cursor = 0_usize;
    while let Some(offset) = find_ci(text.get(cursor..).unwrap_or(""), "outside") {
        let position = cursor.saturating_add(offset);
        let before = text.get(..position).unwrap_or("");
        let name = before
            .split_whitespace()
            .last()
            .and_then(|word| parse_expr_text(trim_clause(word)));
        let tail = text
            .get(position.saturating_add("outside".len())..)
            .unwrap_or("");
        let range_text = trim_clause(tail.get(..cut_clause(tail)).unwrap_or(tail));
        if let (Some(subject), Some((low_text, high_text))) = (name, range_text.split_once(".."))
            && let (Some(low), Some(high)) = (
                parse_expr_text(trim_clause(low_text)),
                parse_expr_text(trim_clause(high_text)),
            )
        {
            let lower = condition("<", subject.clone(), low);
            let upper = condition(">", subject, high);
            let guard = IrExpr::Binary("||".to_owned(), Box::new(lower), Box::new(upper));
            if !rules.guards.iter().any(|(existing, _)| existing == &guard) {
                rules.guards.push((guard, IrExpr::Int(-1)));
            }
        }
        cursor = position.saturating_add("outside".len());
    }
}

fn is_condition(expr: &IrExpr) -> bool {
    match expr {
        IrExpr::Binary(op, left, right) => {
            matches!(op.as_str(), "==" | "!=" | "<" | ">" | "<=" | ">=")
                || (matches!(op.as_str(), "&&" | "||")
                    && is_condition(left)
                    && is_condition(right))
        }
        IrExpr::Unary(op, inner) => op == "!" && is_condition(inner),
        _ => false,
    }
}

pub fn synth_invalid(text: &str, rules: &mut ParsedRules) {
    for segment in segments(text) {
        let trimmed = segment.trim();
        let Some(rest) = strip_prefix_ci(trimmed, "invalid") else {
            continue;
        };
        let lower = rest.to_ascii_lowercase();
        let Some(end) = ["yields", "returns", "gives"]
            .iter()
            .filter_map(|word| lower.find(word))
            .min()
        else {
            continue;
        };
        let list = rest.get(..end).unwrap_or(rest);
        for part in list.split([',', ';']) {
            for clause in part.split(" or ") {
                let clause = clause.trim();
                let Some(cond) = parse_expr_text(clause) else {
                    continue;
                };
                if is_condition(&cond) && !rules.guards.iter().any(|(existing, _)| existing == &cond)
                {
                    rules.guards.push((cond, IrExpr::Int(-1)));
                }
            }
        }
    }
}

pub fn synth_fallback(text: &str, rules: &mut ParsedRules) {
    let known: Vec<String> = rules.lets.iter().map(|(name, _)| name.clone()).collect();
    if let Some(rest) =
        find_ci(text, "otherwise").and_then(|pos| text.get(pos.saturating_add("otherwise".len())..))
    {
        let rest = rest.trim_start();
        let rest = strip_prefix_ci(rest, "result is").unwrap_or(rest);
        let rest = strip_prefix_ci(rest, "return").unwrap_or(rest);
        let collapsed = crate::neuro_agent_ir_synth_piece::collapse_known(rest, &known);
        if let Some(value) = parse_right(&collapsed) {
            rules.fallback = Some(value);
            return;
        }
    }
    if rules.fallback.is_none()
        && (find_ci(text, "yields -1").is_some()
            || find_ci(text, "or -1").is_some()
            || find_ci(text, "otherwise -1").is_some())
    {
        rules.fallback = Some(IrExpr::Int(-1));
    }
}
