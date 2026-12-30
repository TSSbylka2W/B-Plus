use crate::neuro_agent_ir::IrExpr;
use crate::neuro_agent_ir_parse::parse_expr_text;
use crate::neuro_agent_ir_rules::{ParsedRules, keyword_start};

fn trim_pattern(text: &str) -> &str {
    text.trim()
        .trim_matches(|ch: char| matches!(ch, '(' | ')' | '{' | '}' | ','))
}

fn parse_arms(rest: &str, subject: &IrExpr, rules: &mut ParsedRules) -> bool {
    for arm in rest.split([',', ';', '\n']) {
        let arm = arm.trim();
        if arm.is_empty() {
            continue;
        }
        let Some((pattern, value)) = arm.split_once("=>").or_else(|| arm.split_once("->")) else {
            continue;
        };
        let pattern = trim_pattern(pattern);
        let value_text = trim_pattern(value);
        let Some(expr) = parse_expr_text(value_text) else {
            continue;
        };
        let lower = pattern.to_ascii_lowercase();
        if pattern == "_" || matches!(lower.as_str(), "otherwise" | "else" | "иначе") {
            rules.fallback = Some(expr);
            continue;
        }
        let Some(pat) = parse_expr_text(pattern) else {
            continue;
        };
        let condition = IrExpr::Binary("==".to_owned(), Box::new(subject.clone()), Box::new(pat));
        rules.guards.push((condition, expr));
    }
    !rules.guards.is_empty() || rules.fallback.is_some()
}

pub fn parse_match(text: &str) -> Option<ParsedRules> {
    let lower = text.to_ascii_lowercase();
    let start = keyword_start(&lower, "match")?;
    if text
        .get(..start)
        .is_some_and(|prefix| !prefix.trim().is_empty())
    {
        return None;
    }
    let after = text.get(start.saturating_add(5)..)?.trim_start();
    let sep_index = after.find([':', '{'])?;
    let subject_text = after.get(..sep_index)?.trim();
    let subject = parse_expr_text(subject_text)?;
    let rest = after.get(sep_index.saturating_add(1)..)?.trim();
    let rest = rest.strip_suffix('}').unwrap_or(rest).trim();
    let mut rules = ParsedRules::default();
    if !parse_arms(rest, &subject, &mut rules) {
        return None;
    }
    rules.direct_return = true;
    Some(rules)
}
