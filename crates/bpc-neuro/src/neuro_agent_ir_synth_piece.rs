use crate::neuro_agent_ir::IrExpr;
use crate::neuro_agent_ir_parse::parse_expr_text;
use crate::neuro_agent_ir_rules::ParsedRules;
use crate::neuro_agent_ir_synth::{find_ci, segments, trim_clause};

fn is_ident_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn keyword(word: &str) -> bool {
    matches!(
        word,
        "and"
            | "or"
            | "when"
            | "otherwise"
            | "must"
            | "result"
            | "is"
            | "else"
            | "yields"
            | "invalid"
            | "for"
            | "with"
            | "where"
            | "then"
            | "of"
            | "in"
            | "to"
            | "by"
            | "let"
            | "var"
            | "return"
    )
}

pub fn collapse_known(text: &str, known: &[String]) -> String {
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut index = 0_usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_alphabetic() || byte == b'_' {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index = index.saturating_add(1);
            }
            let word = text.get(start..index).unwrap_or("");
            out.push_str(word);
            if known.iter().any(|item| item == word) {
                let mut probe = index;
                while probe < bytes.len() && bytes[probe] == b' ' {
                    probe = probe.saturating_add(1);
                }
                if probe > index {
                    let next_start = probe;
                    let mut next_end = probe;
                    while next_end < bytes.len() && is_ident_char(bytes[next_end]) {
                        next_end = next_end.saturating_add(1);
                    }
                    if next_end > next_start {
                        let next = text.get(next_start..next_end).unwrap_or("");
                        let descriptor = next
                            .bytes()
                            .all(|item| item.is_ascii_lowercase() || item == b'_')
                            && !keyword(next);
                        if descriptor {
                            index = next_end;
                        }
                    }
                }
            }
            continue;
        }
        if byte.is_ascii() {
            out.push(char::from(byte));
            index = index.saturating_add(1);
        } else if let Some(ch) = text.get(index..).and_then(|rest| rest.chars().next()) {
            out.push(ch);
            index = index.saturating_add(ch.len_utf8());
        } else {
            break;
        }
    }
    out
}

fn normalize_logic(text: &str) -> String {
    text.replace(" and ", " && ").replace(" or ", " || ")
}

fn parse_piece(text: &str, known: &[String]) -> Option<IrExpr> {
    let collapsed = collapse_known(trim_clause(text), known);
    parse_expr_text(trim_clause(&collapsed))
}

fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| text.get(prefix.len()..).unwrap_or(""))
}

fn parse_cond_value(text: &str, known: &[String]) -> Option<IrExpr> {
    let when_pos = find_ci(text, " when ")?;
    let otherwise_pos = find_ci(text, "otherwise")?;
    if otherwise_pos <= when_pos {
        return None;
    }
    let then_text = text.get(..when_pos)?;
    let cond_text = text.get(when_pos.saturating_add(6)..otherwise_pos)?;
    let alt_raw = text.get(otherwise_pos.saturating_add(9)..)?.trim();
    let alt_text = strip_prefix_ci(alt_raw, "result is ").unwrap_or(alt_raw);
    let then_expr = parse_piece(then_text, known)?;
    let cond = parse_piece(&normalize_logic(trim_clause(cond_text)), known)?;
    let alt_expr = parse_piece(alt_text, known)?;
    Some(IrExpr::Cond(
        Box::new(cond),
        Box::new(then_expr),
        Box::new(alt_expr),
    ))
}

fn parse_alt_after_eq(alt_raw: &str, known: &[String]) -> Option<IrExpr> {
    let trimmed = strip_prefix_ci(alt_raw.trim(), "result is ").unwrap_or_else(|| alt_raw.trim());
    let value = trimmed
        .split_once('=')
        .map_or(trimmed, |(_, right)| right.trim());
    parse_piece(value, known)
}

fn parse_conditional_let(segment: &str, known: &mut Vec<String>, rules: &mut ParsedRules) {
    let Some(when_pos) = find_ci(segment, " when ") else {
        return;
    };
    let Some(otherwise_pos) = find_ci(segment, "otherwise").filter(|position| *position > when_pos)
    else {
        return;
    };
    let before = segment.get(..when_pos).unwrap_or("");
    let Some((lhs, rhs)) = before.split_once('=') else {
        return;
    };
    let name = lhs.split_whitespace().last().map_or("", trim_clause);
    if name.is_empty() || !name.bytes().all(is_ident_char) {
        return;
    }
    if known.iter().any(|item| item == name) {
        return;
    }
    let then_text = rhs;
    let cond_text = segment
        .get(when_pos.saturating_add(6)..otherwise_pos)
        .unwrap_or("");
    let alt_raw = segment.get(otherwise_pos.saturating_add(9)..).unwrap_or("");
    let Some(then_expr) = parse_piece(then_text, known) else {
        return;
    };
    let Some(cond) = parse_piece(&normalize_logic(trim_clause(cond_text)), known) else {
        return;
    };
    let Some(alt_expr) = parse_alt_after_eq(alt_raw, known) else {
        return;
    };
    rules.lets.push((
        name.to_owned(),
        IrExpr::Cond(Box::new(cond), Box::new(then_expr), Box::new(alt_expr)),
    ));
    known.push(name.to_owned());
}

fn parse_if_result(segment: &str, known: &[String], rules: &mut ParsedRules) {
    let trimmed = segment.trim();
    let Some(rest) = strip_prefix_ci(trimmed, "if ") else {
        return;
    };
    let marker = find_ci(rest, " result is ").or_else(|| find_ci(rest, " -> "));
    let Some(position) = marker else {
        return;
    };
    let marker_len = if rest
        .get(position..)
        .is_some_and(|tail| tail.to_ascii_lowercase().starts_with(" result is "))
    {
        11
    } else {
        4
    };
    let cond_text = rest.get(..position).unwrap_or("");
    let value_text = rest
        .get(position.saturating_add(marker_len)..)
        .unwrap_or("");
    let Some(cond) = parse_piece(&normalize_logic(trim_clause(cond_text)), known) else {
        return;
    };
    let Some(value) =
        parse_cond_value(value_text, known).or_else(|| parse_piece(value_text, known))
    else {
        return;
    };
    if !rules.guards.iter().any(|(existing, _)| existing == &cond) {
        rules.guards.push((cond, value));
    }
}

fn parse_result_fallback(segment: &str, known: &[String], rules: &mut ParsedRules) {
    let trimmed = segment.trim();
    let body = strip_prefix_ci(trimmed, "result is ")
        .or_else(|| strip_prefix_ci(trimmed, "otherwise result is "));
    let Some(body) = body else {
        return;
    };
    if let Some(value) = parse_cond_value(body, known).or_else(|| parse_piece(body, known)) {
        rules.fallback = Some(value);
    }
}

pub fn synth_piece_rules(text: &str, params: &[(String, String)], rules: &mut ParsedRules) {
    let mut known: Vec<String> = params.iter().map(|(name, _)| name.clone()).collect();
    let paragraphs = segments(text);
    for segment in &paragraphs {
        if find_ci(segment, "otherwise").is_some() && find_ci(segment, " when ").is_some() {
            parse_conditional_let(segment, &mut known, rules);
        }
    }
    for segment in &paragraphs {
        parse_if_result(segment, &known, rules);
    }
    for segment in &paragraphs {
        parse_result_fallback(segment, &known, rules);
    }
}
