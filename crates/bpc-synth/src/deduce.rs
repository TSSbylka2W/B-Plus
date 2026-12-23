use crate::ast::ident;
use crate::axiom_db::{AxiomDb, AxiomParam};
use crate::deduce_search::{
    Candidate, MAX_STEPS, collect_round, merge_pool, push_solution, satisfies,
};
use crate::proof::{Interval, apply_requirement};
use crate::verify::{function_contracts, verify_deduction};
use bpc_parser::ast::{Expr, FunctionItem};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeductionStep {
    pub axiom: String,
    pub args: Vec<Expr>,
    pub result: Expr,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Deduction {
    pub term: Expr,
    pub body: Expr,
    pub ensured: Expr,
    pub steps: Vec<DeductionStep>,
    pub cost: u32,
}

pub fn deduce(
    db: &AxiomDb,
    params: &[AxiomParam],
    requires: &[Expr],
    goal: &Expr,
) -> Option<Deduction> {
    let mut env = BTreeMap::new();
    for param in params {
        env.insert(param.name.clone(), Interval::full());
    }
    for clause in requires {
        apply_requirement(clause, &mut env);
    }
    for candidate in search(db, params, &env, requires, goal) {
        if verify_deduction(params, requires, goal, &candidate.body).is_ok() {
            return Some(Deduction {
                term: candidate.term,
                body: candidate.body,
                ensured: goal.clone(),
                steps: candidate.steps,
                cost: candidate.cost,
            });
        }
    }
    None
}

pub fn deduce_call(db: &AxiomDb, function: &FunctionItem) -> Option<Deduction> {
    let params: Vec<AxiomParam> = function
        .params
        .iter()
        .map(|param| AxiomParam {
            name: param.name.clone(),
            ty: param.ty.clone(),
        })
        .collect();
    let (requires, ensures) = function_contracts(function);
    let goal = ensures.first()?;
    deduce(db, &params, &requires, goal)
}

fn search(
    db: &AxiomDb,
    params: &[AxiomParam],
    env: &BTreeMap<String, Interval>,
    requires: &[Expr],
    goal: &Expr,
) -> Vec<Candidate> {
    let mut pool: Vec<Candidate> = params
        .iter()
        .map(|param| Candidate {
            term: ident(&param.name),
            body: ident(&param.name),
            steps: Vec::new(),
            cost: 0,
        })
        .collect();
    let mut solutions: Vec<Candidate> = Vec::new();
    for candidate in &pool {
        if satisfies(goal, &candidate.body, env, requires) {
            push_solution(&mut solutions, candidate.clone());
        }
    }
    for _ in 0..MAX_STEPS {
        let fresh = collect_round(&pool, db, env, requires);
        if fresh.is_empty() {
            break;
        }
        for candidate in &fresh {
            if satisfies(goal, &candidate.body, env, requires) {
                push_solution(&mut solutions, candidate.clone());
            }
        }
        let before = pool.len();
        merge_pool(&mut pool, fresh);
        if pool.len() == before {
            break;
        }
    }
    solutions.sort_by_key(|candidate| (candidate.steps.len(), candidate.cost));
    solutions.truncate(8);
    solutions
}
