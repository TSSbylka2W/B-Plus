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

fn parse_arg(part: &str) -> Option<i64> {
    let text = part.trim();
    let value = text.rsplit_once(':').map_or(text, |(_, tail)| tail.trim());
    value.parse::<i64>().ok()
}

fn call_args(lhs: &str, params: usize) -> Option<Vec<Atom>> {
    let open = lhs.find('(')?;
    let close = lhs.rfind(')')?;
    let args_raw = lhs.get(open.saturating_add(1)..close)?;
    let mut args = Vec::new();
    for part in args_raw.split(',') {
        args.push(Atom::Int(parse_arg(part)?));
    }
    if args.len() != params {
        return None;
    }
    Some(args)
}

fn push_assert_case(out: &mut Vec<Case>, inner: &str, params: usize) -> bool {
    let Some((lhs, rhs)) = inner.split_once("==") else {
        return false;
    };
    let Some(args) = call_args(lhs, params) else {
        return false;
    };
    let Some(target) = const_int(rhs) else {
        return false;
    };
    let case = Case {
        args,
        expected: Expected::Plain(Atom::Int(target)),
    };
    if !out.contains(&case) {
        out.push(case);
    }
    true
}

fn const_int(text: &str) -> Option<i64> {
    let bytes: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut index = 0_usize;
    let value = eval_sum(&bytes, &mut index)?;
    if index == bytes.len() {
        Some(value)
    } else {
        None
    }
}

fn eval_sum(bytes: &[u8], index: &mut usize) -> Option<i64> {
    let mut value = eval_product(bytes, index)?;
    while let Some(&op) = bytes.get(*index) {
        if op != b'+' && op != b'-' {
            break;
        }
        *index = index.saturating_add(1);
        let rhs = eval_product(bytes, index)?;
        value = if op == b'+' {
            value.saturating_add(rhs)
        } else {
            value.saturating_sub(rhs)
        };
    }
    Some(value)
}

fn eval_product(bytes: &[u8], index: &mut usize) -> Option<i64> {
    let mut value = eval_atom(bytes, index)?;
    while let Some(&op) = bytes.get(*index) {
        if op != b'*' && op != b'/' && op != b'%' {
            break;
        }
        *index = index.saturating_add(1);
        let rhs = eval_atom(bytes, index)?;
        if (op == b'/' || op == b'%') && rhs == 0 {
            return None;
        }
        value = match op {
            b'*' => value.saturating_mul(rhs),
            b'/' => value.saturating_div(rhs),
            _ => value.checked_rem(rhs).unwrap_or(0),
        };
    }
    Some(value)
}

fn eval_atom(bytes: &[u8], index: &mut usize) -> Option<i64> {
    let &first = bytes.get(*index)?;
    if first == b'(' {
        *index = index.saturating_add(1);
        let value = eval_sum(bytes, index)?;
        if bytes.get(*index) != Some(&b')') {
            return None;
        }
        *index = index.saturating_add(1);
        return Some(value);
    }
    let mut sign = 1_i64;
    if first == b'-' {
        sign = -1;
        *index = index.saturating_add(1);
    }
    let start = *index;
    while bytes.get(*index).is_some_and(u8::is_ascii_digit) {
        *index = index.saturating_add(1);
    }
    let digits = bytes.get(start..*index)?;
    let text = std::str::from_utf8(digits).ok()?;
    let value = text.parse::<i64>().ok()?;
    Some(value.saturating_mul(sign))
}

fn collect_assignments(text: &str, params: usize) -> Vec<(String, Vec<Atom>)> {
    let mut out: Vec<(String, Vec<Atom>)> = Vec::new();
    let mut offset = 0_usize;
    while let Some(found) = text.get(offset..).and_then(|rest| rest.find("let ")) {
        let at = offset.saturating_add(found);
        let rest = text.get(at.saturating_add(4)..).unwrap_or("");
        let Some(name_end) = rest.find(':').or_else(|| rest.find('=')) else {
            break;
        };
        let name = rest.get(..name_end).unwrap_or("").trim();
        let Some(eq) = rest.find('=') else {
            break;
        };
        let tail = rest.get(eq.saturating_add(1)..).unwrap_or("");
        let Some(open) = tail.find('(') else {
            offset = at.saturating_add(4);
            continue;
        };
        let Some(close) = matching_close(tail, open) else {
            break;
        };
        let call = tail.get(..close.saturating_add(1)).unwrap_or("");
        if let Some(args) = call_args(call, params)
            && !name.is_empty()
            && !out.iter().any(|item| item.0 == name)
        {
            out.push((name.to_owned(), args));
        }
        offset = at.saturating_add(4);
    }
    out
}

pub fn assert_cases_from_text(text: &str, params: usize) -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    let assignments = collect_assignments(text, params);
    let mut offset = 0_usize;
    while let Some(found) = text.get(offset..).and_then(|rest| rest.find("assert(")) {
        let at = offset.saturating_add(found).saturating_add("assert".len());
        let Some(close) = matching_close(text, at) else {
            break;
        };
        if let Some(inner) = text.get(at.saturating_add(1)..close)
            && !push_assert_case(&mut out, inner, params)
            && let Some((lhs, rhs)) = inner.split_once("==")
        {
            let name = lhs.trim();
            let args = assignments
                .iter()
                .find(|item| item.0 == name)
                .map(|item| item.1.clone());
            if let (Some(args), Some(value)) = (args, const_int(rhs)) {
                let case = Case {
                    args,
                    expected: Expected::Plain(Atom::Int(value)),
                };
                if !out.contains(&case) {
                    out.push(case);
                }
            }
        }
        offset = close.saturating_add(1);
    }
    out
}

pub fn assert_cases(diagnostics: &[VerifyDiagnostic], params: usize) -> Vec<Case> {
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

#[cfg(test)]
mod tests {
    use super::assert_cases_from_text;
    use crate::neuro_agent_cegis_expr::{Atom, Expected};

    #[test]
    fn extracts_named_call_assignments_with_const_folding() {
        let text = "let inverse: i64 = solver(value: 1, divisor: 3, modulus: 11)\n    assert(inverse == 4)\n    let other: i64 = solver(value: 5, divisor: 7, modulus: 13)\n    assert(other == 2 * 5 % 13)";
        let cases = assert_cases_from_text(text, 3);
        assert_eq!(cases.len(), 2);
        assert_eq!(
            cases[0].args,
            vec![Atom::Int(1), Atom::Int(3), Atom::Int(11)]
        );
        assert_eq!(cases[0].expected, Expected::Plain(Atom::Int(4)));
        assert_eq!(cases[1].expected, Expected::Plain(Atom::Int(10)));
    }
}
