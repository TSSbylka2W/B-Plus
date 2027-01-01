use crate::neuro_agent_ir::IrExpr;
use crate::neuro_agent_ir_parse::parse_expr_text;
use crate::neuro_agent_ir_rules::ParsedRules;

const CUT_WORDS: [&str; 12] = [
    "must",
    "when",
    "where",
    "yields",
    "otherwise",
    "else",
    "invalid",
    "result",
    "and",
    "or",
    "for",
    "with",
];

pub fn find_ci(text: &str, needle: &str) -> Option<usize> {
    text.to_ascii_lowercase().find(&needle.to_ascii_lowercase())
}

pub fn trim_clause(text: &str) -> &str {
    text.trim()
        .trim_matches(|ch: char| matches!(ch, ',' | '.' | ';' | ':'))
}

pub fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

pub fn cut_clause(text: &str) -> usize {
    let bytes = text.as_bytes();
    for (index, ch) in text.char_indices() {
        if matches!(ch, ';' | '\n' | ',') {
            return index;
        }
        if ch == '.'
            && bytes
                .get(index.saturating_add(1))
                .is_none_or(|next| next.is_ascii_whitespace())
        {
            return index;
        }
        if ch.is_whitespace() {
            let rest = text.get(index..).unwrap_or("").trim_start();
            let word: String = rest
                .chars()
                .take_while(|item| is_ident_char(*item))
                .collect();
            if CUT_WORDS.contains(&word.to_ascii_lowercase().as_str()) {
                return index;
            }
        }
    }
    text.len()
}

pub fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| text.get(prefix.len()..).unwrap_or(""))
}

pub fn segments(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0_usize;
    let bytes = text.as_bytes();
    let mut index = 0_usize;
    while index < bytes.len() {
        let byte = bytes[index];
        let boundary = byte == b';'
            || byte == b'\n'
            || (byte == b'.'
                && bytes
                    .get(index.saturating_add(1))
                    .is_none_or(|next| next.is_ascii_whitespace()));
        if boundary {
            if let Some(part) = text.get(start..index)
                && !part.trim().is_empty()
            {
                out.push(part);
            }
            let step = usize::from(byte == b'.') + 1;
            start = index.saturating_add(step);
            index = start;
            continue;
        }
        index = index.saturating_add(1);
    }
    if let Some(part) = text.get(start..)
        && !part.trim().is_empty()
    {
        out.push(part);
    }
    out
}

pub fn parse_right(text: &str) -> Option<IrExpr> {
    let cleaned = trim_clause(text.trim_start());
    let piece = trim_clause(cleaned.get(..cut_clause(cleaned)).unwrap_or(cleaned));
    parse_expr_text(piece)
}

pub fn condition(op: &str, left: IrExpr, right: IrExpr) -> IrExpr {
    IrExpr::Binary(op.to_owned(), Box::new(left), Box::new(right))
}

pub fn synth_rules(text: &str, params: &[(String, String)]) -> ParsedRules {
    let mut rules = ParsedRules::default();
    crate::neuro_agent_ir_synth_piece::synth_piece_rules(text, params, &mut rules);
    crate::neuro_agent_ir_synth_rules::synth_defs(text, params, &mut rules);
    crate::neuro_agent_ir_synth_rules::synth_arrows(text, &mut rules);
    crate::neuro_agent_ir_synth_table::synth_tables(text, params, &mut rules);
    crate::neuro_agent_ir_synth_rules::synth_must(text, &mut rules);
    crate::neuro_agent_ir_synth_rules::synth_outside(text, &mut rules);
    crate::neuro_agent_ir_synth_rules::synth_invalid(text, &mut rules);
    crate::neuro_agent_ir_synth_rules::synth_fallback(text, &mut rules);
    rules
}

#[cfg(test)]
mod tests {
    use super::synth_rules;
    use crate::neuro_agent_ir::IrExpr;
    use crate::neuro_agent_ir_rules::parse_rules;

    fn params(names: &[&str]) -> Vec<(String, String)> {
        names
            .iter()
            .map(|name| ((*name).to_owned(), "i64".to_owned()))
            .collect()
    }

    #[test]
    fn parses_must_rule_with_fallback() {
        let rules = synth_rules("value must be <= 256, otherwise -1", &params(&["value"]));
        assert_eq!(rules.guards.len(), 1);
        assert!(rules.fallback.is_some());
        assert_eq!(
            parse_rules("value must be <= 256, otherwise -1")
                .guards
                .len(),
            0
        );
    }

    #[test]
    fn parses_arrow_table_and_fallback() {
        let spec = "Invalid current outside 0..3 yields -1. Transitions (current, signal) -> (next_state, output): (0,0)->(2,1), (1,0)->(3,2). result is next_state * 16 + output, or -1 for invalid input";
        let rules = synth_rules(spec, &params(&["current", "signal"]));
        assert_eq!(rules.guards.len(), 3);
        assert!(rules.fallback.is_some());
    }

    #[test]
    fn parses_arrow_clauses() {
        let spec = "if state == 2 and signal == 1 -> 33; otherwise -> 0";
        let rules = synth_rules(spec, &params(&["state", "signal"]));
        assert_eq!(rules.guards.len(), 1);
        assert_eq!(rules.fallback, Some(IrExpr::Int(0)));
    }

    #[test]
    fn builds_branch_ir_from_spec_prose() {
        let task = crate::neuro_agent::AgentTask::new(
            crate::verify_pool_types::CodeLanguage::BPlus,
            "src/dispatch.bplus",
            "fn dispatch(state: i64, signal: i64) -> i64",
        )
        .with_spec("if state == 2 and signal == 1 -> 32; otherwise -> 0");
        let plan = crate::neuro_agent_plan::plan_task(&task, "");
        assert!(plan.ir.explicit_rules > 0);
        let candidates = crate::neuro_agent_ir_codegen::ir_candidates(&task, &plan);
        assert_eq!(candidates.len(), 1);
        assert!(candidates[0].contains("if (state == 2) && (signal == 1)"));
        assert!(candidates[0].contains("return 0"));
    }
}
