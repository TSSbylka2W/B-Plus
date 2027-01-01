use crate::neuro_agent_cegis_expr::{
    Atom, Case, E, Expected, collect_int_matches, eval_bool, eval_int, render,
};

const MAX_IF_CANDIDATES: usize = 4;
const MAX_BRANCH_EXPRS: usize = 2;

pub fn eval_if_int(cond: &E, then: &E, other: &E, args: &[Atom]) -> Option<i64> {
    if eval_bool(cond, args)? {
        eval_int(then, args)
    } else {
        eval_int(other, args)
    }
}

pub fn eval_if_bool(cond: &E, then: &E, other: &E, args: &[Atom]) -> Option<bool> {
    if eval_bool(cond, args)? {
        eval_bool(then, args)
    } else {
        eval_bool(other, args)
    }
}

pub fn render_if(cond: &E, then: &E, other: &E, names: &[String], else_kw: &str) -> String {
    format!(
        "if {} {{ {} }} {else_kw} {{ {} }}",
        render(cond, names, else_kw),
        render(then, names, else_kw),
        render(other, names, else_kw)
    )
}

fn case_target(case: &Case) -> Option<i64> {
    match &case.expected {
        Expected::Plain(Atom::Int(value))
        | Expected::Opt(Some(Atom::Int(value)))
        | Expected::Res(Ok(Atom::Int(value)))
        | Expected::Res(Err(Atom::Int(value))) => Some(*value),
        _ => None,
    }
}

fn int_vars(cases: &[Case]) -> Vec<usize> {
    let mut out = Vec::new();
    for case in cases {
        for (index, atom) in case.args.iter().enumerate() {
            if matches!(atom, Atom::Int(_)) && !out.contains(&index) {
                out.push(index);
            }
        }
    }
    out
}

fn threshold_pair(var: usize, value: i64) -> Vec<(usize, E)> {
    let mut out = Vec::new();
    let variable = E::Var(var);
    let constant = E::Const(value);
    for op in [">=", ">", "<=", "<", "==", "!="] {
        out.push((
            var,
            E::Bin(
                op.to_owned(),
                Box::new(variable.clone()),
                Box::new(constant.clone()),
            ),
        ));
        out.push((
            var,
            E::Bin(
                op.to_owned(),
                Box::new(constant.clone()),
                Box::new(variable.clone()),
            ),
        ));
    }
    out
}

fn conditions(vars: &[usize]) -> Vec<E> {
    let mut single: Vec<(usize, E)> = Vec::new();
    for &var in vars {
        single.extend(threshold_pair(var, 0));
    }
    let mut out: Vec<E> = single.iter().map(|(_, expr)| expr.clone()).collect();
    for left in &single {
        for right in &single {
            if left.0 >= right.0 {
                continue;
            }
            out.push(E::Bin(
                "&&".to_owned(),
                Box::new(left.1.clone()),
                Box::new(right.1.clone()),
            ));
        }
    }
    for &left in vars {
        for &right in vars {
            if left == right {
                continue;
            }
            for op in ["<", "<=", ">", ">=", "==", "!="] {
                out.push(E::Bin(
                    op.to_owned(),
                    Box::new(E::Var(left)),
                    Box::new(E::Var(right)),
                ));
            }
        }
    }
    out
}

fn branch_exprs(cases: &[Case], indices: &[usize]) -> Vec<E> {
    if indices.is_empty() {
        return vec![E::Const(0)];
    }
    let Some(first) = indices.first().and_then(|index| cases.get(*index)) else {
        return Vec::new();
    };
    let Some(target) = case_target(first) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for expr in collect_int_matches(&first.args, target) {
        let valid = indices.iter().all(|index| {
            cases.get(*index).is_some_and(|case| {
                case_target(case).is_some_and(|want| eval_int(&expr, &case.args) == Some(want))
            })
        });
        if valid && !out.contains(&expr) {
            out.push(expr);
        }
        if out.len() >= MAX_BRANCH_EXPRS {
            break;
        }
    }
    out
}

pub fn collect_if_matches(cases: &[Case]) -> Vec<E> {
    if cases.is_empty() {
        return Vec::new();
    }
    let vars = int_vars(cases);
    if vars.is_empty() {
        return Vec::new();
    }
    let mut seen: Vec<Vec<bool>> = Vec::new();
    let mut out: Vec<E> = Vec::new();
    for cond in conditions(&vars) {
        let mut flags = Vec::with_capacity(cases.len());
        let mut valid = true;
        for case in cases {
            match eval_bool(&cond, &case.args) {
                Some(flag) => flags.push(flag),
                None => {
                    valid = false;
                    break;
                }
            }
        }
        if !valid || !flags.iter().any(|flag| *flag) || flags.iter().all(|flag| *flag) {
            continue;
        }
        if seen.contains(&flags) {
            continue;
        }
        seen.push(flags.clone());
        let mut true_idx = Vec::new();
        let mut false_idx = Vec::new();
        for (index, flag) in flags.iter().enumerate() {
            if *flag {
                true_idx.push(index);
            } else {
                false_idx.push(index);
            }
        }
        let thens = branch_exprs(cases, &true_idx);
        let elses = branch_exprs(cases, &false_idx);
        if thens.is_empty() || elses.is_empty() {
            continue;
        }
        for then in &thens {
            for other in &elses {
                let expr = E::If(
                    Box::new(cond.clone()),
                    Box::new(then.clone()),
                    Box::new(other.clone()),
                );
                let all_valid = cases.iter().all(|case| {
                    case_target(case).is_some_and(|want| eval_int(&expr, &case.args) == Some(want))
                });
                if all_valid && !out.contains(&expr) {
                    out.push(expr);
                }
                if out.len() >= MAX_IF_CANDIDATES {
                    return out;
                }
            }
        }
    }
    out
}
