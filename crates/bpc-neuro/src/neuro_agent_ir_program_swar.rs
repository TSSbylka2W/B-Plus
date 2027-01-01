use crate::neuro_agent_ir::{IrExpr, IrStmt};
use crate::neuro_agent_ir_program_util::{
    ProgramParts, bin, call, guard, int, let_stmt, parse_expr_prose, return_stmt, split_periods,
    split_top, strip_ci, var,
};
use crate::neuro_agent_ir_synth::{find_ci, trim_clause};

fn is_ident_word(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn first_word(text: &str) -> &str {
    text.trim()
        .split(|ch: char| ch.is_ascii_whitespace() || ch == ',')
        .next()
        .unwrap_or("")
}

fn ident_after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    let position = find_ci(text, marker)?;
    let rest = text
        .get(position.saturating_add(marker.len())..)?
        .trim_start();
    let word = first_word(rest);
    is_ident_word(word).then_some(word)
}

fn last_word_before(text: &str, marker: &str, prefix: &str) -> Option<String> {
    let position = find_ci(text, marker)?;
    let before = text.get(..position)?.to_ascii_lowercase();
    let start = before.rfind(prefix)?;
    let rest = before.get(start.saturating_add(prefix.len())..)?.trim();
    let word = first_word(rest);
    (!word.is_empty()).then(|| word.to_owned())
}

fn parse_invalid_guard(segment: &str, known: &[String]) -> Option<IrStmt> {
    let rest = strip_ci(segment, "invalid ")?;
    let position = find_ci(rest, " yields ")?;
    let cond_text = rest.get(..position).unwrap_or("");
    let value_text = rest
        .get(position.saturating_add(" yields ".len())..)
        .unwrap_or("");
    let cond = parse_expr_prose(cond_text, known)?;
    let value = parse_expr_prose(value_text, known)?;
    Some(guard(cond, value))
}

fn parse_let_sentence(segment: &str, known: &mut Vec<String>) -> Option<Vec<IrStmt>> {
    let body = strip_ci(segment, "let ")?;
    let mut out = Vec::new();
    for part in split_top(body, &[',']) {
        let (lhs, rhs) = part.split_once('=')?;
        let name = trim_clause(lhs).trim();
        if !is_ident_word(name) {
            return None;
        }
        let expr = parse_expr_prose(rhs, known)?;
        out.push(let_stmt(name, expr));
        known.push(name.to_owned());
    }
    Some(out)
}

fn parse_select_case_value(value_text: &str, known: &[String]) -> Option<(IrExpr, Option<String>)> {
    let lower = value_text.to_ascii_lowercase();
    if lower.contains("index of the ") && lower.contains(" set bit of ") {
        let operand = ident_after(value_text, "set bit of ")?;
        let nth = last_word_before(value_text, " set bit of ", "the ")?;
        let nth_name = known
            .iter()
            .find(|item| item.eq_ignore_ascii_case(&nth))
            .cloned()
            .unwrap_or(nth);
        let expr = call("select_bit", vec![var(operand), var(&nth_name)]);
        return Some((expr, Some(nth_name)));
    }
    if lower.contains("select-bit result on ") {
        let operand = ident_after(value_text, "select-bit result on ")?;
        let nth_name = known
            .iter()
            .find(|item| item.to_ascii_lowercase().contains("nth"))
            .cloned()
            .unwrap_or_else(|| "nth".to_owned());
        let expr = call("select_bit", vec![var(operand), var(&nth_name)]);
        return Some((expr, Some(nth_name)));
    }
    let expr = parse_expr_prose(value_text, known)?;
    Some((expr, None))
}

fn parse_case_sentence(
    segment: &str,
    params: &[(String, String)],
    known: &[String],
    selector: &str,
    nth_hint: &mut Option<String>,
) -> Option<IrStmt> {
    let position = find_ci(segment, " yields ")?;
    let left = segment.get(..position).unwrap_or("").trim();
    let value_text = segment
        .get(position.saturating_add(" yields ".len())..)
        .unwrap_or("");
    let mut parts = left.split_whitespace();
    let name = parts.next()?;
    if name != selector {
        return None;
    }
    let value = parts.next()?.parse::<i64>().ok()?;
    if !params.iter().any(|(param, _)| param == name) {
        return None;
    }
    let (expr, hint) = parse_select_case_value(value_text, known)?;
    if nth_hint.is_none() {
        *nth_hint = hint;
    }
    let cond = bin("==", var(selector), int(value));
    Some(guard(cond, expr))
}

pub fn synth_swar(text: &str, params: &[(String, String)]) -> Option<ProgramParts> {
    let lower = text.to_ascii_lowercase();
    if !lower.contains("popcount") || !lower.contains("selector") {
        return None;
    }
    let selector = params
        .iter()
        .find(|(name, _)| {
            name.eq_ignore_ascii_case("selector") || name.to_ascii_lowercase().contains("select")
        })
        .map(|(name, _)| name.clone())?;
    let segments = split_periods(text);
    let mut known: Vec<String> = params.iter().map(|(name, _)| name.clone()).collect();
    let mut stmts = Vec::new();
    let mut nth_hint: Option<String> = None;
    let mut case_count = 0_usize;
    for segment in &segments {
        let trimmed = segment.trim();
        if trimmed.is_empty() {
            continue;
        }
        if strip_ci(trimmed, "invalid ").is_some() {
            stmts.push(parse_invalid_guard(trimmed, &known)?);
            continue;
        }
        if strip_ci(trimmed, "let ").is_some() {
            stmts.extend(parse_let_sentence(trimmed, &mut known)?);
            continue;
        }
        if let Some(case_guard) =
            parse_case_sentence(trimmed, params, &known, &selector, &mut nth_hint)
        {
            stmts.push(case_guard);
            case_count += 1;
        }
    }
    if case_count == 0 {
        return None;
    }
    stmts.push(return_stmt(int(-1)));
    Some(ProgramParts {
        globals: Vec::new(),
        stmts,
        looped: lower.contains("while") || lower.contains("index"),
    })
}
