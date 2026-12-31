use crate::neuro_agent_ir::IrStmt;
use crate::neuro_agent_ir_program_util::{
    ProgramParts, bin, call, find_ident_after, guard, int, let_stmt, parse_expr_prose, rename_var,
    return_stmt, split_periods, split_top, strip_ci, var,
};
use crate::neuro_agent_ir_synth::{find_ci, trim_clause};

fn param_named<'a>(params: &'a [(String, String)], wanted: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
        .map(|(name, _)| name.as_str())
}

fn find_modulus(params: &[(String, String)]) -> Option<&str> {
    param_named(params, "modulus")
        .or_else(|| {
            params
                .iter()
                .find(|(name, _)| name.to_ascii_lowercase().contains("mod"))
                .map(|(name, _)| name.as_str())
        })
        .or_else(|| params.last().map(|(name, _)| name.as_str()))
}

fn find_divisor<'a>(text: &str, params: &'a [(String, String)]) -> Option<&'a str> {
    if let Some(position) = find_ci(text, "gcd(") {
        let rest = text.get(position.saturating_add(4)..).unwrap_or("");
        let end = rest.find([',', ')']).unwrap_or(rest.len());
        let word = rest.get(..end).unwrap_or("").trim();
        if let Some(found) = params
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(word))
        {
            return Some(found.0.as_str());
        }
    }
    let modulus = find_modulus(params)?;
    let lower = text.to_ascii_lowercase();
    let inverse_pos = lower.find("modular inverse").unwrap_or(0);
    let before = text.get(..inverse_pos).unwrap_or(text);
    let before_lower = before.to_ascii_lowercase();
    params
        .iter()
        .filter(|(name, _)| name != modulus)
        .find(|(name, _)| before_lower.contains(&name.to_ascii_lowercase()))
        .map(|(name, _)| name.as_str())
}

fn guard_clause(clause: &str, known: &[String], value: &crate::neuro_agent_ir::IrExpr) -> Option<IrStmt> {
    let cleaned = trim_clause(clause.trim());
    if cleaned.to_ascii_lowercase().contains("no inverse") {
        return None;
    }
    let cond = parse_expr_prose(cleaned, known)?;
    Some(guard(cond, value.clone()))
}

fn parse_guard_sentence(
    segment: &str,
    known: &[String],
) -> Option<(Vec<IrStmt>, bool)> {
    let rest = strip_ci(segment, "result is ")?;
    let when_pos = find_ci(rest, " when ")?;
    let value_text = rest.get(..when_pos).unwrap_or("");
    let value = parse_expr_prose(value_text, known)?;
    let clauses_text = rest.get(when_pos.saturating_add(6)..).unwrap_or("");
    let mut guards = Vec::new();
    let mut has_inverse = false;
    for part in split_top(clauses_text, &[',']) {
        let cleaned = part.trim().trim_start_matches("or ").trim();
        let lower = cleaned.to_ascii_lowercase();
        if lower.contains("no inverse") {
            has_inverse = true;
            continue;
        }
        let clause = cleaned.strip_suffix(" or").unwrap_or(cleaned);
        if let Some(guard_stmt) = guard_clause(clause, known, &value) {
            guards.push(guard_stmt);
        }
    }
    if guards.is_empty() && !has_inverse {
        return None;
    }
    Some((guards, has_inverse))
}

fn parse_result_sentence(segment: &str, known: &[String]) -> Option<crate::neuro_agent_ir::IrExpr> {
    let rest = strip_ci(segment, "result is ")?;
    if find_ci(rest, " when ").is_some() {
        return None;
    }
    let body = find_ci(rest, " as ").map_or(rest, |position| rest.get(..position).unwrap_or(rest));
    parse_expr_prose(body, known)
}

pub fn synth_modular(text: &str, params: &[(String, String)]) -> Option<ProgramParts> {
    let lower = text.to_ascii_lowercase();
    if !lower.contains("modular inverse") || !lower.contains("residue") {
        return None;
    }
    if !params.iter().any(|(name, _)| name.to_ascii_lowercase().contains("mod")) {
        return None;
    }
    let inverse_name = find_ident_after(text, &lower, "modular inverse")?.to_owned();
    let inverse_var = "inverse_value";
    let modulus = find_modulus(params)?.to_owned();
    let divisor = find_divisor(text, params)?.to_owned();
    let known: Vec<String> = params.iter().map(|(name, _)| name.clone()).collect();
    let segments = split_periods(text);
    let mut guards = Vec::new();
    let mut has_inverse = false;
    for segment in &segments {
        let trimmed = segment.trim();
        if strip_ci(trimmed, "result is ").is_none() {
            continue;
        }
        if find_ci(trimmed, " when ").is_some()
            && let Some((items, inverse)) = parse_guard_sentence(trimmed, &known)
        {
            guards.extend(items);
            has_inverse = has_inverse || inverse;
        }
    }
    let result = segments
        .iter()
        .find_map(|segment| parse_result_sentence(segment.trim(), &known).map(|expr| (segment, expr)));
    let result = match result {
        Some((segment, _)) => {
            let mut extended = known.clone();
            extended.push(inverse_name.clone());
            parse_result_sentence(segment.trim(), &extended)?
        }
        None => return None,
    };
    let mapped_result = rename_var(&result, &inverse_name, inverse_var);
    let mut stmts = guards;
    stmts.push(let_stmt(
        inverse_var,
        call("mod_inverse", vec![var(&divisor), var(&modulus)]),
    ));
    if has_inverse || lower.contains("no inverse exists") {
        stmts.push(guard(
            bin("<", var(inverse_var), int(0)),
            int(-1),
        ));
    }
    stmts.push(return_stmt(mapped_result));
    Some(ProgramParts {
        globals: Vec::new(),
        stmts,
        looped: true,
    })
}
