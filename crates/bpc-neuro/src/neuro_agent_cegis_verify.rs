use crate::neuro_agent_cegis_expr::{
    Atom, Case, E, Expected, atom_parts, collect_bool_matches, collect_int_matches, eval_bool,
    eval_int, render,
};
use crate::neuro_agent_cegis_if::collect_if_matches;

const MAX_CEGIS_CANDIDATES: usize = 8;

fn valid_across(expr: &E, prefix: &str, suffix: &str, cases: &[Case]) -> bool {
    cases.iter().all(|case| {
        let Some((atom, case_prefix, case_suffix)) = atom_parts(&case.expected) else {
            return false;
        };
        if case_prefix != prefix || case_suffix != suffix {
            return false;
        }
        match atom {
            Atom::Int(target) => eval_int(expr, &case.args) == Some(*target),
            Atom::Bool(target) => eval_bool(expr, &case.args) == Some(*target),
            Atom::Str(_) | Atom::Ints(_) => false,
        }
    })
}

fn push_body(out: &mut Vec<String>, body: String) -> bool {
    if !out.iter().any(|item| item == &body) {
        out.push(body);
    }
    out.len() >= MAX_CEGIS_CANDIDATES
}

pub fn candidate_bodies_multi(cases: &[Case], names: &[String], else_kw: &str) -> Vec<String> {
    if cases.is_empty() {
        return Vec::new();
    }
    if cases
        .iter()
        .all(|case| matches!(case.expected, Expected::Opt(None)))
    {
        return vec!["None".to_owned()];
    }
    let mut out: Vec<String> = Vec::new();
    for case in cases {
        let Some((atom, prefix, suffix)) = atom_parts(&case.expected) else {
            continue;
        };
        let exprs = match atom {
            Atom::Int(target) => collect_int_matches(&case.args, *target),
            Atom::Bool(target) => collect_bool_matches(&case.args, *target),
            Atom::Str(_) | Atom::Ints(_) => Vec::new(),
        };
        for expr in exprs {
            if !valid_across(&expr, prefix, suffix, cases) {
                continue;
            }
            let body = format!("{prefix}{}{suffix}", render(&expr, names, else_kw));
            if push_body(&mut out, body) {
                return out;
            }
        }
    }
    let Some((_, prefix, suffix)) = cases.first().and_then(|case| atom_parts(&case.expected))
    else {
        return out;
    };
    for expr in collect_if_matches(cases) {
        if !valid_across(&expr, prefix, suffix, cases) {
            continue;
        }
        let body = format!("{prefix}{}{suffix}", render(&expr, names, else_kw));
        if push_body(&mut out, body) {
            return out;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::candidate_bodies_multi;
    use crate::neuro_agent_cegis_expr::{Case, Expected, parse_atom, parse_expected};

    fn case(arg: &str, expected: &str) -> Case {
        Case {
            args: vec![parse_atom(arg).unwrap_or_else(|| parse_atom("0").expect("zero"))],
            expected: parse_expected(expected).unwrap_or(Expected::Opt(None)),
        }
    }

    fn multi(args: &[&str], expected: &str) -> Case {
        Case {
            args: args
                .iter()
                .map(|arg| parse_atom(arg).unwrap_or_else(|| parse_atom("0").expect("zero")))
                .collect(),
            expected: parse_expected(expected).unwrap_or(Expected::Opt(None)),
        }
    }

    #[test]
    fn keeps_only_expressions_consistent_with_all_counterexamples() {
        let cases = vec![case("7", "14"), case("3", "6")];
        let names = vec!["a".to_owned()];
        let bodies = candidate_bodies_multi(&cases, &names, "otherwise");
        assert!(bodies.iter().any(|item| item == "(a * 2)"), "{bodies:?}");
        assert!(bodies.iter().any(|item| item == "(a + a)"), "{bodies:?}");
        let rejected = vec![case("7", "14"), case("3", "5")];
        let bodies = candidate_bodies_multi(&rejected, &names, "otherwise");
        assert!(!bodies.iter().any(|item| item == "(a * 2)"), "{bodies:?}");
    }

    #[test]
    fn synthesizes_modulo_division_and_guard_branch() {
        let mod_cases = vec![
            multi(&["11", "3"], "2"),
            multi(&["7", "4"], "3"),
            multi(&["5", "2"], "1"),
        ];
        let pair = vec!["a".to_owned(), "b".to_owned()];
        let mods = candidate_bodies_multi(&mod_cases, &pair, "otherwise");
        assert!(mods.iter().any(|item| item == "(a % b)"), "{mods:?}");
        let div_cases = vec![
            multi(&["11", "3", "13"], "3"),
            multi(&["7", "4", "13"], "1"),
            multi(&["5", "2", "11"], "2"),
        ];
        let triple = vec!["a".to_owned(), "b".to_owned(), "m".to_owned()];
        let divs = candidate_bodies_multi(&div_cases, &triple, "otherwise");
        assert!(divs.iter().any(|item| item == "(a / b)"), "{divs:?}");
        let guard = vec![
            multi(&["2", "3"], "5"),
            multi(&["0", "0"], "0"),
            multi(&["-1", "5"], "0"),
            multi(&["4", "-2"], "0"),
        ];
        let guarded = candidate_bodies_multi(&guard, &pair, "otherwise");
        assert!(
            guarded
                .iter()
                .any(|item| item.contains("if ") && item.contains("otherwise")),
            "{guarded:?}"
        );
        let rust = candidate_bodies_multi(&guard, &pair, "else");
        assert!(
            rust.iter().any(|item| item.contains("} else {")),
            "{rust:?}"
        );
    }

    #[test]
    fn synthesizes_max_branch_for_two_arguments() {
        let cases = vec![
            multi(&["2", "9"], "9"),
            multi(&["7", "3"], "7"),
            multi(&["4", "4"], "4"),
        ];
        let names = vec!["a".to_owned(), "b".to_owned()];
        let bodies = candidate_bodies_multi(&cases, &names, "otherwise");
        assert!(
            bodies
                .iter()
                .any(|item| item.contains("if ") && item.contains("otherwise")),
            "{bodies:?}"
        );
    }
}
