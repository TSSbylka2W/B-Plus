use crate::neuro_agent_ir::IrStmt;
use crate::neuro_agent_ir_program_util::{
    ProgramParts, assign, bin, guard, if_stmt, parse_expr_prose, return_stmt, split_periods,
    split_top, strip_ci, var,
};
use crate::neuro_agent_ir_synth::{find_ci, trim_clause};

fn is_ident(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn parse_globals(segments: &[&str], known: &mut Vec<String>) -> Vec<(String, String, i64)> {
    let mut globals = Vec::new();
    for segment in segments {
        let lower = segment.to_ascii_lowercase();
        if !lower.contains("global") || !lower.contains("state") {
            continue;
        }
        let Some(state_pos) = find_ci(segment, "state") else {
            continue;
        };
        let Some(init_pos) = find_ci(segment, "initially") else {
            continue;
        };
        if init_pos <= state_pos {
            continue;
        }
        let names_text = segment
            .get(state_pos.saturating_add("state".len())..init_pos)
            .unwrap_or("");
        let init_text = segment
            .get(init_pos.saturating_add("initially".len())..)
            .unwrap_or("");
        let init = init_text
            .split(|ch: char| !ch.is_ascii_digit() && ch != '-')
            .find(|item| !item.is_empty())
            .and_then(|item| item.parse::<i64>().ok())
            .unwrap_or(0);
        for part in names_text.split(',') {
            let name = trim_clause(part).trim();
            if !is_ident(name) {
                continue;
            }
            globals.push((name.to_owned(), "i64".to_owned(), init));
            if !known.iter().any(|item| item == name) {
                known.push(name.to_owned());
            }
        }
    }
    globals
}

fn split_else(text: &str) -> Option<(&str, Option<&str>)> {
    let position = find_ci(text, "else")?;
    let before = text.get(..position).unwrap_or("");
    let after = text.get(position.saturating_add(4)..).unwrap_or("");
    Some((before, Some(after)))
}

fn parse_if_piece(piece: &str, known: &[String]) -> Option<Vec<IrStmt>> {
    let after = strip_ci(piece, "if ")?;
    let marker = find_ci(after, " result is ")?;
    let cond_text = after.get(..marker).unwrap_or("");
    let rest = after
        .get(marker.saturating_add(" result is ".len())..)
        .unwrap_or("");
    let cond = parse_expr_prose(cond_text, known)?;
    let (then_text, else_text) = match split_else(rest) {
        Some((before, after)) => (before, after),
        None => (rest, None),
    };
    let then_expr = parse_expr_prose(then_text, known)?;
    let mut out = vec![guard(cond, then_expr)];
    if let Some(else_body) = else_text {
        out.extend(parse_body(else_body, known)?);
    }
    Some(out)
}

fn parse_assign_piece(piece: &str, known: &[String]) -> Option<IrStmt> {
    if let Some((lhs, rhs)) = piece.split_once("+=") {
        let name = lhs.trim();
        if !is_ident(name) {
            return None;
        }
        let value = parse_expr_prose(rhs, known)?;
        return Some(assign(name, bin("+", var(name), value)));
    }
    let (lhs, rhs) = piece.split_once('=')?;
    let name = lhs.trim();
    if !is_ident(name) {
        return None;
    }
    let value = parse_expr_prose(rhs, known)?;
    Some(assign(name, value))
}

fn parse_body(text: &str, known: &[String]) -> Option<Vec<IrStmt>> {
    let trimmed = text.trim().trim_start_matches([';', ',', ' ']);
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    if strip_ci(trimmed, "if ").is_some() {
        return parse_if_piece(trimmed, known);
    }
    let mut out = Vec::new();
    for part in split_top(trimmed, &[',', ';']) {
        let piece = trim_clause(part.trim());
        if piece.is_empty() {
            continue;
        }
        if let Some(rest) = strip_ci(piece, "result is ") {
            out.push(return_stmt(parse_expr_prose(rest, known)?));
            continue;
        }
        if let Some(rest) = strip_ci(piece, "return ") {
            out.push(return_stmt(parse_expr_prose(rest, known)?));
            continue;
        }
        out.push(parse_assign_piece(piece, known)?);
    }
    Some(out)
}

fn parse_mode(segment: &str, known: &[String]) -> Option<IrStmt> {
    let when_pos = find_ci(segment, " when ")?;
    let colon_rel = segment.get(when_pos..)?.find(':')?;
    let colon = when_pos.saturating_add(colon_rel);
    let cond_text = segment.get(when_pos.saturating_add(6)..colon).unwrap_or("");
    let body_text = segment.get(colon.saturating_add(1)..).unwrap_or("");
    let cond = parse_expr_prose(cond_text, known)?;
    let body = parse_body(body_text, known)?;
    Some(if_stmt(cond, body))
}

fn parse_yield_guard(segment: &str, known: &[String]) -> Option<IrStmt> {
    let pos = find_ci(segment, " yields ")?;
    let cond_text = segment.get(..pos).unwrap_or("");
    let value_text = segment
        .get(pos.saturating_add(" yields ".len())..)
        .unwrap_or("");
    let cond = parse_expr_prose(cond_text, known)?;
    let value = parse_expr_prose(value_text, known)?;
    Some(guard(cond, value))
}

fn parse_definition(
    segment: &str,
    known: &mut Vec<String>,
) -> Option<(String, crate::neuro_agent_ir::IrExpr)> {
    let (lhs, rhs) = segment.split_once(" = ")?;
    let name = trim_clause(lhs).trim();
    if !is_ident(name) {
        return None;
    }
    let expr = parse_expr_prose(rhs, known)?;
    known.push(name.to_owned());
    Some((name.to_owned(), expr))
}

pub fn synth_ring(text: &str, params: &[(String, String)]) -> Option<ProgramParts> {
    let lower = text.to_ascii_lowercase();
    if !lower.contains("global") || !lower.contains("state") {
        return None;
    }
    let segments = split_periods(text);
    let mut known: Vec<String> = params.iter().map(|(name, _)| name.clone()).collect();
    let globals = parse_globals(&segments, &mut known);
    if globals.is_empty() {
        return None;
    }
    let mut stmts = Vec::new();
    for segment in &segments {
        let trimmed = segment.trim();
        if trimmed.is_empty()
            || (trimmed.to_ascii_lowercase().contains("global")
                && trimmed.to_ascii_lowercase().contains("initially"))
        {
            continue;
        }
        if find_ci(trimmed, " yields ").is_some() {
            stmts.push(parse_yield_guard(trimmed, &known)?);
            continue;
        }
        if find_ci(trimmed, " when ").is_some() && trimmed.contains(':') {
            stmts.push(parse_mode(trimmed, &known)?);
            continue;
        }
        if let Some((name, expr)) = parse_definition(trimmed, &mut known) {
            stmts.push(crate::neuro_agent_ir_program_util::let_stmt(&name, expr));
            continue;
        }
        return None;
    }
    Some(ProgramParts {
        globals,
        stmts,
        looped: false,
    })
}
