use crate::ast::{call, ident, render_expr, strip};
use crate::axiom_db::{Axiom, AxiomDb};
use crate::deduce::DeductionStep;
use crate::egraph::optimize_expr;
use crate::egraph_node::Algebra;
use crate::proof::{Interval, predicate};
use crate::unify::substitute;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind};
use std::collections::BTreeMap;

pub const MAX_TERMS: usize = 16;
pub const MAX_STEPS: usize = 3;
pub const MAX_ARGS: usize = 3;
pub const MAX_COMBOS: usize = 32;

#[derive(Clone)]
pub struct Candidate {
    pub term: Expr,
    pub body: Expr,
    pub steps: Vec<DeductionStep>,
    pub cost: u32,
}

pub fn collect_round(
    pool: &[Candidate],
    db: &AxiomDb,
    env: &BTreeMap<String, Interval>,
    requires: &[Expr],
) -> Vec<Candidate> {
    let axioms: Vec<(&Axiom, Expr)> = db
        .axioms()
        .iter()
        .filter(|axiom| !axiom.params.is_empty() && axiom.params.len() <= MAX_ARGS)
        .filter_map(|axiom| axiom_rhs(axiom).map(|rhs| (axiom, rhs)))
        .collect();
    let mut fresh: Vec<Candidate> = Vec::new();
    for (axiom, rhs) in &axioms {
        for combo in combos(pool.len(), axiom.params.len(), MAX_COMBOS) {
            let Some(candidate) = instantiate(axiom, rhs, pool, &combo, env, requires) else {
                continue;
            };
            let key = render_expr(&candidate.term);
            let seen = pool
                .iter()
                .chain(fresh.iter())
                .any(|existing| render_expr(&existing.term) == key);
            if !seen {
                fresh.push(candidate);
            }
        }
    }
    fresh
}

pub fn merge_pool(pool: &mut Vec<Candidate>, fresh: Vec<Candidate>) {
    for candidate in fresh {
        let key = render_expr(&candidate.term);
        if let Some(existing) = pool
            .iter_mut()
            .find(|current| render_expr(&current.term) == key)
        {
            if (candidate.steps.len(), candidate.cost) < (existing.steps.len(), existing.cost) {
                *existing = candidate;
            }
        } else {
            pool.push(candidate);
        }
    }
    pool.sort_by_key(|candidate| (candidate.steps.len(), candidate.cost));
    pool.truncate(MAX_TERMS);
}

pub fn push_solution(solutions: &mut Vec<Candidate>, candidate: Candidate) {
    let key = render_expr(&candidate.term);
    if solutions
        .iter()
        .any(|existing| render_expr(&existing.term) == key)
    {
        return;
    }
    solutions.push(candidate);
}

fn instantiate(
    axiom: &Axiom,
    rhs: &Expr,
    pool: &[Candidate],
    combo: &[usize],
    env: &BTreeMap<String, Interval>,
    requires: &[Expr],
) -> Option<Candidate> {
    let mut bindings = BTreeMap::new();
    let mut args = Vec::new();
    let mut steps: Vec<DeductionStep> = Vec::new();
    for (param, &index) in axiom.params.iter().zip(combo) {
        let chosen = pool.get(index)?;
        bindings.insert(param.name.clone(), chosen.body.clone());
        args.push(chosen.term.clone());
        for step in &chosen.steps {
            if !steps
                .iter()
                .any(|existing| step_key(existing) == step_key(step))
            {
                steps.push(step.clone());
            }
        }
    }
    for requirement in &axiom.requires {
        let instantiated = substitute(requirement, &bindings);
        if !predicate(&instantiated, env, requires) {
            return None;
        }
    }
    let ensured = substitute(rhs, &bindings);
    let (body, cost) = optimize_expr(&ensured, Algebra::Ring).unwrap_or((ensured, 1));
    let term = call(ident(&axiom.name), args.clone());
    steps.push(DeductionStep {
        axiom: axiom.name.clone(),
        args,
        result: term.clone(),
    });
    Some(Candidate {
        term,
        body,
        steps,
        cost,
    })
}

fn step_key(step: &DeductionStep) -> String {
    let args: Vec<String> = step.args.iter().map(render_expr).collect();
    format!("{}({})", step.axiom, args.join(","))
}

pub fn satisfies(
    goal: &Expr,
    body: &Expr,
    env: &BTreeMap<String, Interval>,
    requires: &[Expr],
) -> bool {
    let mut bindings = BTreeMap::new();
    bindings.insert("result".to_owned(), body.clone());
    let instantiated = substitute(goal, &bindings);
    predicate(&instantiated, env, requires)
}

fn axiom_rhs(axiom: &Axiom) -> Option<Expr> {
    if axiom.ensures.len() != 1 {
        return None;
    }
    let clause = strip(&axiom.ensures[0]);
    let ExprKind::Binary {
        op: BinaryOp::Equal,
        left,
        right,
    } = &clause.kind
    else {
        return None;
    };
    match (&strip(left).kind, &strip(right).kind) {
        (ExprKind::Identifier(name), _) if name == "result" => Some((**right).clone()),
        (_, ExprKind::Identifier(name)) if name == "result" => Some((**left).clone()),
        _ => None,
    }
}

fn combos(count: usize, arity: usize, limit: usize) -> Vec<Vec<usize>> {
    let mut result = vec![Vec::new()];
    for _ in 0..arity {
        let mut next = Vec::new();
        for prefix in &result {
            for index in 0..count {
                if next.len() >= limit {
                    return next;
                }
                let mut item = prefix.clone();
                item.push(index);
                next.push(item);
            }
        }
        result = next;
    }
    result
}
