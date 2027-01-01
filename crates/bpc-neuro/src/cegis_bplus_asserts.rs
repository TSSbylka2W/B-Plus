use crate::neuro_agent_cegis_expr::{Atom, Case, Expected};
use crate::verify_pool_types::VerifyDiagnostic;

fn matching_close(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0_i32;
    let mut index = open;
    while index < bytes.len() {
        match bytes[index] {
            b'(' => depth = depth.saturating_add(1),
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
        index = index.saturating_add(1);
    }
    None
}

fn push_assert_case(out: &mut Vec<Case>, inner: &str, params: usize) {
    let Some((lhs, rhs)) = inner.split_once("==") else {
        return;
    };
    let Some(open) = lhs.find('(') else {
        return;
    };
    let Some(close) = lhs.rfind(')') else {
        return;
    };
    let Some(args_raw) = lhs.get(open.saturating_add(1)..close) else {
        return;
    };
    let mut args = Vec::new();
    for part in args_raw.split(',') {
        let Ok(value) = part.trim().parse::<i64>() else {
            return;
        };
        args.push(Atom::Int(value));
    }
    if args.len() != params {
        return;
    }
    let Ok(target) = rhs.trim().parse::<i64>() else {
        return;
    };
    let case = Case {
        args,
        expected: Expected::Plain(Atom::Int(target)),
    };
    if !out.contains(&case) {
        out.push(case);
    }
}

pub(crate) fn assert_cases_from_text(text: &str, params: usize) -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    let mut offset = 0_usize;
    while let Some(found) = text.get(offset..).and_then(|rest| rest.find("assert(")) {
        let at = offset.saturating_add(found).saturating_add("assert".len());
        let Some(close) = matching_close(text, at) else {
            break;
        };
        if let Some(inner) = text.get(at.saturating_add(1)..close) {
            push_assert_case(&mut out, inner, params);
        }
        offset = close.saturating_add(1);
    }
    out
}

pub(super) fn assert_cases(diagnostics: &[VerifyDiagnostic], params: usize) -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    for diag in diagnostics {
        for case in assert_cases_from_text(&diag.message, params) {
            if !out.contains(&case) {
                out.push(case);
            }
        }
    }
    out
}
