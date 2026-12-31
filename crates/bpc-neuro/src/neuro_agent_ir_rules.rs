use crate::neuro_agent_ir::IrExpr;
use crate::neuro_agent_ir_parse::parse_expr_text;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RuleStep {
    Let { name: String, expr: IrExpr },
    Guard { cond: IrExpr, ret: IrExpr },
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ParsedRules {
    pub lets: Vec<(String, IrExpr)>,
    pub guards: Vec<(IrExpr, IrExpr)>,
    pub steps: Vec<RuleStep>,
    pub fallback: Option<IrExpr>,
    pub direct_return: bool,
}

impl ParsedRules {
    pub fn has_explicit(&self) -> bool {
        !self.guards.is_empty() || !self.lets.is_empty() || self.direct_return
    }
}

fn keyword_end(text: &str, word: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    let mut cursor = 0_usize;
    while cursor < lower.len() {
        let offset = lower.get(cursor..)?.find(word)?;
        let start = cursor.saturating_add(offset);
        let end = start.saturating_add(word.len());
        let before_ok = start == 0
            || !lower
                .as_bytes()
                .get(start.saturating_sub(1))
                .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
        let after_ok = !lower
            .as_bytes()
            .get(end)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
        if before_ok && after_ok {
            return Some(end);
        }
        cursor = end;
    }
    None
}

pub fn keyword_start(text: &str, word: &str) -> Option<usize> {
    keyword_end(text, word).map(|end| end.saturating_sub(word.len()))
}

fn if_position(lower: &str) -> Option<usize> {
    ["if", "when", "если"]
        .iter()
        .filter_map(|word| keyword_start(lower, word))
        .min()
}

fn split_fallback_marker(text: &str) -> (&str, Option<&str>) {
    let lower = text.to_ascii_lowercase();
    let positions = ["otherwise", "else", "иначе"]
        .iter()
        .filter_map(|word| keyword_start(&lower, word).map(|pos| (pos, word.len())));
    if let Some((pos, len)) = positions.min_by_key(|(pos, _)| *pos) {
        return (
            text.get(..pos).unwrap_or(text),
            text.get(pos.saturating_add(len)..),
        );
    }
    (text, None)
}

fn trim_clause(text: &str) -> &str {
    text.trim()
        .trim_matches(|ch: char| matches!(ch, ',' | '.' | ';' | ':'))
        .trim()
}

fn parse_guard_segment(segment: &str, rules: &mut ParsedRules) {
    let lower = segment.to_ascii_lowercase();
    let ret_pos = keyword_start(&lower, "return")
        .or_else(|| keyword_start(&lower, "верни"))
        .or_else(|| keyword_start(&lower, "вернуть"));
    let if_pos = if_position(&lower);
    let (Some(if_pos), Some(ret_pos)) = (if_pos, ret_pos) else {
        return;
    };
    let cond_start = if_pos.saturating_add(if_word_len(&lower[if_pos..]));
    let (cond_text, ret_text) = if ret_pos > cond_start {
        (
            segment.get(cond_start..ret_pos).unwrap_or(""),
            segment.get(ret_pos..).unwrap_or(""),
        )
    } else if ret_pos < if_pos {
        (
            segment.get(cond_start..).unwrap_or(""),
            segment.get(ret_pos..if_pos).unwrap_or(""),
        )
    } else {
        return;
    };
    let (ret_part, fallback_part) = split_fallback_marker(strip_return_word(ret_text));
    let ret_clean = trim_clause(ret_part);
    let cond = trim_clause(cond_text);
    if let (Some(condition), Some(value)) =
        (parse_expr_text(cond), parse_expr_text(ret_clean))
    {
        rules.guards.push((condition.clone(), value.clone()));
        rules.steps.push(RuleStep::Guard {
            cond: condition,
            ret: value,
        });
        if let Some(fallback_text) = fallback_part {
            let fallback_text = trim_clause(strip_return_word(fallback_text));
            if let Some(expr) = parse_expr_text(fallback_text) {
                rules.fallback = Some(expr);
            }
        }
    }
}

fn if_word_len(lower_from_if: &str) -> usize {
    if lower_from_if.starts_with("если") {
        "если".len()
    } else if lower_from_if.starts_with("when") {
        4
    } else {
        2
    }
}

fn parse_fallback(segment: &str, rules: &mut ParsedRules) {
    let lower = segment.to_ascii_lowercase();
    let Some(end) = ["otherwise", "else", "иначе", "в противном случае"]
        .iter()
        .find_map(|word| keyword_end(&lower, word))
    else {
        return;
    };
    let rest = segment.get(end..).unwrap_or("").trim();
    let rest = strip_return_word(rest);
    if let Some(expr) = parse_expr_text(trim_clause(rest)) {
        rules.fallback = Some(expr);
    }
}

fn strip_return_word(text: &str) -> &str {
    let lower = text.to_ascii_lowercase();
    for word in ["return", "верни", "вернуть"] {
        if let Some(end) = keyword_end(&lower, word) {
            return text.get(end..).unwrap_or(text).trim();
        }
    }
    text
}

fn parse_two_way(segment: &str, rules: &mut ParsedRules) {
    let lower = segment.to_ascii_lowercase();
    let if_pos = if_position(&lower);
    let ret_pos = keyword_start(&lower, "return")
        .or_else(|| keyword_start(&lower, "верни"))
        .or_else(|| keyword_start(&lower, "вернуть"));
    if if_pos.is_some() && ret_pos.is_some() {
        parse_guard_segment(segment, rules);
        return;
    }
    if ["otherwise", "else", "иначе", "в противном случае"]
        .iter()
        .any(|word| keyword_end(&lower, word).is_some())
    {
        parse_fallback(segment, rules);
        return;
    }
    if let Some(ret_pos) = ret_pos {
        let starts_return = segment
            .get(..ret_pos)
            .is_some_and(|prefix| prefix.trim().is_empty());
        let rest = segment.get(ret_pos..).unwrap_or("").trim();
        let rest = strip_return_word(rest);
        if !rest.is_empty()
            && let Some(expr) = parse_expr_text(trim_clause(rest))
        {
            if starts_return {
                rules.direct_return = true;
            }
            rules.fallback = Some(expr);
        }
    }
}

fn parse_let(segment: &str, rules: &mut ParsedRules) -> bool {
    let lower = segment.to_ascii_lowercase();
    let end = keyword_end(&lower, "let").or_else(|| keyword_end(&lower, "var"));
    let Some(end) = end else {
        return false;
    };
    let rest = segment.get(end..).unwrap_or("").trim();
    let Some((name, value)) = rest.split_once('=') else {
        return false;
    };
    let name = name.trim();
    if name.is_empty() || !name.bytes().all(is_ident_char) {
        return false;
    }
    if let Some(expr) = parse_expr_text(trim_clause(value)) {
        rules.lets.push((name.to_owned(), expr.clone()));
        rules.steps.push(RuleStep::Let {
            name: name.to_owned(),
            expr,
        });
        return true;
    }
    false
}

fn is_ident_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn split_segments(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0_usize;
    for (index, ch) in text.char_indices() {
        if matches!(ch, ';' | '\n' | ',') {
            if let Some(part) = text.get(start..index)
                && !part.trim().is_empty()
            {
                out.push(part);
            }
            start = index.saturating_add(ch.len_utf8());
        }
    }
    if let Some(part) = text.get(start..)
        && !part.trim().is_empty()
    {
        out.push(part);
    }
    out
}

pub fn parse_rules(text: &str) -> ParsedRules {
    if let Some(rules) = crate::neuro_agent_ir_match::parse_match(text) {
        return rules;
    }
    let mut rules = ParsedRules::default();
    let segments = split_segments(text);
    let multi = segments.len() > 1;
    for segment in &segments {
        if parse_let(segment, &mut rules) {
            continue;
        }
        parse_two_way(segment, &mut rules);
    }
    if multi && rules.guards.is_empty() && rules.lets.is_empty() {
        rules.direct_return = false;
        rules.fallback = None;
    } else if multi {
        rules.direct_return = false;
    }
    rules
}
