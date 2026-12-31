use crate::neuro_agent_cegis_expr::{
    Atom, Case, E, Expected, atom_parts, collect_bool_matches, collect_int_matches, eval_bool,
    eval_int, render,
};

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

pub fn candidate_bodies_multi(cases: &[Case], names: &[String]) -> Vec<String> {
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
            let body = format!("{prefix}{}{suffix}", render(&expr, names));
            if !out.iter().any(|item| item == &body) {
                out.push(body);
                if out.len() >= MAX_CEGIS_CANDIDATES {
                    return out;
                }
            }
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

    #[test]
    fn keeps_only_expressions_consistent_with_all_counterexamples() {
        let cases = vec![case("7", "14"), case("3", "6")];
        let names = vec!["a".to_owned()];
        let bodies = candidate_bodies_multi(&cases, &names);
        assert!(bodies.iter().any(|item| item == "(a * 2)"), "{bodies:?}");
        assert!(bodies.iter().any(|item| item == "(a + a)"), "{bodies:?}");
        let rejected = vec![case("7", "14"), case("3", "5")];
        let bodies = candidate_bodies_multi(&rejected, &names);
        assert!(!bodies.iter().any(|item| item == "(a * 2)"), "{bodies:?}");
    }
}
