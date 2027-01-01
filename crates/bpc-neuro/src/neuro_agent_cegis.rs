use crate::decoder_guard::parse_contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_cegis_expr::{Atom, Case, Expected, parse_atom, parse_expected};
use crate::neuro_agent_cegis_verify::candidate_bodies_multi;
use crate::neuro_agent_codegen_common::header_line;
use crate::verify_pool_types::CodeLanguage;

fn split_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0_i32;
    let mut in_string = false;
    let mut start = 0_usize;
    for (index, ch) in text.char_indices() {
        if ch == '"' {
            in_string = !in_string;
            continue;
        }
        if in_string {
            continue;
        }
        match ch {
            '(' | '[' | '{' => depth = depth.saturating_add(1),
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(text.get(start..index).unwrap_or("").trim().to_owned());
                start = index.saturating_add(1);
            }
            _ => {}
        }
    }
    let tail = text.get(start..).unwrap_or("").trim();
    if !tail.is_empty() {
        out.push(tail.to_owned());
    }
    out
}

fn call_text(tail: &str) -> Option<String> {
    let open = tail.find('(')?;
    let mut depth = 0_i32;
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in tail.char_indices() {
        if index < open {
            continue;
        }
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '(' => depth = depth.saturating_add(1),
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return tail.get(..index.saturating_add(1)).map(str::to_owned);
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_side(line: &str, marker: &str) -> Option<String> {
    let start = line.find(marker)?.saturating_add(marker.len());
    let tail = line.get(start..)?.trim_start();
    let end = [" | ", "; ", " bpc_call="]
        .iter()
        .filter_map(|item| tail.find(item))
        .min()
        .unwrap_or(tail.len());
    Some(tail.get(..end)?.trim().to_owned())
}

fn parse_expected_side(line: &str, marker: &str) -> Option<Expected> {
    let raw = extract_side(line, marker)?;
    let mut candidate = raw.trim();
    loop {
        if let Some(parsed) = parse_expected(candidate) {
            return Some(parsed);
        }
        let (head, _) = candidate.rsplit_once(' ')?;
        candidate = head.trim_end();
    }
}

fn parse_case_line(line: &str) -> Option<Case> {
    let marker = "bpc_call=";
    let pos = line.find(marker)?;
    let tail = line.get(pos.saturating_add(marker.len())..)?.trim_start();
    let call = call_text(tail)?;
    let open = call.find('(')?;
    let close = call.rfind(')')?;
    let inner = call.get(open.saturating_add(1)..close)?;
    let args: Option<Vec<Atom>> = split_args(inner)
        .iter()
        .map(|item| parse_atom(item))
        .collect();
    let expected = parse_expected_side(line, "right:")?;
    Some(Case {
        args: args?,
        expected,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Counterexample {
    pub call: String,
    pub left: String,
    pub right: String,
    pub line: String,
}

fn marker_tail(line: &str, marker: &str) -> String {
    let Some(start) = line.find(marker) else {
        return String::new();
    };
    let tail = line.get(start.saturating_add(marker.len())..).unwrap_or("");
    let trimmed = tail.trim_start();
    let end = [" | ", "; ", " bpc_call="]
        .iter()
        .filter_map(|item| trimmed.find(item))
        .min()
        .unwrap_or(trimmed.len());
    trimmed
        .get(..end)
        .unwrap_or("")
        .trim()
        .trim_end_matches(';')
        .trim()
        .to_owned()
}

pub fn parse_counterexamples(feedback: &str) -> Vec<Counterexample> {
    let mut out: Vec<Counterexample> = Vec::new();
    for raw in feedback.lines() {
        let line = raw.trim();
        if !line.contains("bpc_call=") {
            continue;
        }
        let call = call_text(
            line.get(line.find("bpc_call=").unwrap_or(0).saturating_add(9)..)
                .unwrap_or(""),
        )
        .unwrap_or_default();
        if call.is_empty() {
            continue;
        }
        let item = Counterexample {
            call,
            left: marker_tail(line, "left:"),
            right: marker_tail(line, "right:"),
            line: line.chars().take(400).collect(),
        };
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

pub fn parse_cases(feedback: &str) -> Vec<Case> {
    let marker = "bpc_call=";
    let mut out = Vec::new();
    let mut offset = 0_usize;
    while let Some(found) = feedback.get(offset..).and_then(|rest| rest.find(marker)) {
        let at = offset.saturating_add(found);
        let line_start = feedback
            .get(..at)
            .and_then(|head| head.rfind('\n'))
            .map_or(0, |index| index.saturating_add(1));
        let line_end = feedback
            .get(at..)
            .and_then(|rest| rest.find('\n'))
            .map_or(feedback.len(), |index| at.saturating_add(index));
        if let Some(line) = feedback.get(line_start..line_end)
            && let Some(case) = parse_case_line(line)
            && !out.contains(&case)
        {
            out.push(case);
        }
        offset = at.saturating_add(marker.len());
    }
    out
}

pub fn pbe_candidates(task: &AgentTask, feedback: &str, history: &[Case]) -> Vec<String> {
    if task.language != CodeLanguage::Rust
        || crate::neuro_agent_signature::struct_name(&task.signature).is_some()
    {
        return Vec::new();
    }
    let mut cases = history.to_vec();
    for case in parse_cases(feedback) {
        if !cases.contains(&case) {
            cases.push(case);
        }
    }
    let contract = parse_contract(&task.signature);
    let expected_args = contract.params.len();
    cases.retain(|case| case.args.len() == expected_args);
    if cases.is_empty() {
        return Vec::new();
    }
    let names: Vec<String> = contract
        .params
        .iter()
        .map(|(name, _)| name.clone())
        .collect();
    let header = header_line(task);
    let mut out = Vec::new();
    for body in candidate_bodies_multi(&cases, &names, "else") {
        let source = format!("{header} {{\n    {body}\n}}\n");
        if !out.iter().any(|item| item == &source) {
            out.push(source);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{parse_cases, parse_counterexamples, pbe_candidates};
    use crate::neuro_agent::AgentTask;
    use crate::verify_pool_types::CodeLanguage;

    fn task(signature: &str) -> AgentTask {
        AgentTask::new(CodeLanguage::Rust, "src/pbe.rs", signature)
    }

    #[test]
    fn synthesizes_expression_from_counterexample_call() {
        let task = task("pub fn mix(a: i64, b: i64) -> i64");
        let feedback = "E-ORACLE-TEST: rust tests failed: 0/1 passed; failed=t; assertion failed: bpc_call=mix(7, 2) | left: 9 | right: 14";
        let sources = pbe_candidates(&task, feedback, &[]);
        assert!(!sources.is_empty(), "{sources:?}");
        assert!(
            sources
                .iter()
                .any(|item| item.contains('a') && item.contains('b')),
            "{sources:?}"
        );
    }

    #[test]
    fn wraps_option_and_result_expected_values() {
        let opt_task = task("pub fn pick(a: i64) -> Option<i64>");
        let feedback = "E-ORACLE-TEST: failed: bpc_call=pick(3) | left: None | right: Some(6)";
        let sources = pbe_candidates(&opt_task, feedback, &[]);
        assert!(
            sources.iter().any(|item| item.contains("Some(")),
            "{sources:?}"
        );
        let result_task = task("pub fn step(a: i64) -> Result<i64, i64>");
        let result_feedback =
            "E-ORACLE-TEST: failed: bpc_call=step(3) | left: Ok(0) | right: Ok(7)";
        let result_sources = pbe_candidates(&result_task, result_feedback, &[]);
        assert!(
            result_sources.iter().any(|item| item.contains("Ok(")),
            "{result_sources:?}"
        );
    }

    #[test]
    fn preserves_method_counterexample_context_for_struct_tasks() {
        let feedback = "E-ORACLE-TEST: assertion failed: bpc_call=ring.pop() | left: None | right: Some(99)\nE-ORACLE-TEST: assertion failed: bpc_call=crate::parse_packet(&packet) | left: Err(0) | right: Ok(12)";
        let counterexamples = parse_counterexamples(feedback);
        assert_eq!(counterexamples.len(), 2);
        assert_eq!(counterexamples[0].call, "ring.pop()");
        assert_eq!(counterexamples[0].left, "None");
        assert_eq!(counterexamples[0].right, "Some(99)");
        assert!(counterexamples[1].call.contains("parse_packet"));
        let cases = parse_cases(feedback);
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].args.len(), 0);
        let ring_task = task("pub struct SpscRing");
        assert_eq!(pbe_candidates(&ring_task, feedback, &cases).len(), 0);
    }

    #[test]
    fn accumulates_counterexample_history_across_iterations() {
        let task = task("pub fn mix(a: i64, b: i64) -> i64");
        let first = "E-ORACLE-TEST: failed: bpc_call=mix(7, 2) | left: 9 | right: 14";
        let history = parse_cases(first);
        assert_eq!(history.len(), 1);
        let second = "E-ORACLE-TEST: failed: bpc_call=mix(3, 2) | left: 3 | right: 6";
        let sources = pbe_candidates(&task, second, &history);
        assert!(
            sources.iter().any(|item| item.contains(" * 2")),
            "{sources:?}"
        );
        let inconsistent = "E-ORACLE-TEST: failed: bpc_call=mix(3, 2) | left: 3 | right: 7";
        let filtered = pbe_candidates(&task, inconsistent, &history);
        assert!(
            !filtered.iter().any(|item| item.contains(" * 2")),
            "{filtered:?}"
        );
    }

    #[test]
    fn parses_string_and_collection_arguments_from_oracle_feedback() {
        let first =
            "E-ORACLE-TEST: failed: bpc_call=krate::kv_sum(\"a=1,b=2\") | left: 0 | right: 3";
        let cases = parse_cases(first);
        assert_eq!(cases.len(), 1);
        let second = "E-ORACLE-TEST: failed: bpc_call=krate::f(vec![1, 2, 3]) | left: 0 | right: 6";
        assert_eq!(parse_cases(second).len(), 1);
        let third = "E-ORACLE-TEST: failed: bpc_call=krate::f(9) | left: 0 | right: Some(3) p";
        assert_eq!(parse_cases(third).len(), 1);
    }
}
