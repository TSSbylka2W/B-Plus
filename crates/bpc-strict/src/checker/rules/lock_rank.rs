use super::Rules;
use super::domain::State;
use super::extended::walk;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, ExprKind, ItemKind, Literal, Program, StateMember, UnaryOp};
use bpc_resolver::DefId;
use std::collections::{BTreeMap, HashMap};

pub type LockRanks = BTreeMap<DefId, i128>;

pub fn analyze_lock_ranks(program: &Program, refs: &HashMap<ByteSpan, DefId>) -> LockRanks {
    let mut ranks = LockRanks::new();
    let mut collect = |expr: &Expr| {
        let ExprKind::Call { callee, args } = &expr.kind else {
            return;
        };
        let ExprKind::Identifier(name) = &callee.kind else {
            return;
        };
        if name != "mutex_rank" {
            return;
        }
        let Some(id) = args.first().and_then(|arg| root_target(arg, refs)) else {
            return;
        };
        let Some(rank) = args.get(1).and_then(rank_literal) else {
            return;
        };
        ranks.entry(id).or_insert(rank);
    };
    for item in program.items() {
        match &item.kind {
            ItemKind::Function(function) => walk::visit_block(&function.body, &mut collect),
            ItemKind::Entry(entry) => walk::visit_block(&entry.body, &mut collect),
            ItemKind::Global(statement) => walk::visit_stmt(statement, &mut collect),
            ItemKind::Impl(implementation) => {
                for method in &implementation.methods {
                    walk::visit_block(&method.body, &mut collect);
                }
            }
            ItemKind::State(state_item) => {
                for member in &state_item.members {
                    visit_state_member(member, &mut collect);
                }
            }
            ItemKind::Pipeline(pipeline) => {
                for resource in &pipeline.resources {
                    for statement in &resource.statements {
                        walk::visit_stmt(statement, &mut collect);
                    }
                }
                for pass in &pipeline.passes {
                    for statement in &pass.statements {
                        walk::visit_stmt(statement, &mut collect);
                    }
                }
            }
            ItemKind::Struct(_)
            | ItemKind::Enum(_)
            | ItemKind::Trait(_)
            | ItemKind::Fire(_)
            | ItemKind::Import(_) => {}
        }
    }
    ranks
}

fn visit_state_member(member: &StateMember, visit: &mut impl FnMut(&Expr)) {
    match member {
        StateMember::Var(statement) => walk::visit_stmt(statement, visit),
        StateMember::Entry(block) | StateMember::Exit(block) => {
            walk::visit_block(block, visit);
        }
        StateMember::Transition(transition) => {
            if let Some(guard) = &transition.guard {
                walk::visit_expr(guard, visit);
            }
            if let Some(body) = &transition.body {
                walk::visit_block(body, visit);
            }
        }
    }
}

pub(super) fn rank_literal(expr: &Expr) -> Option<i128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => {
            text.parse::<i128>().ok().filter(|rank| *rank >= 0)
        }
        ExprKind::Paren(inner) => rank_literal(inner),
        _ => None,
    }
}

fn root_target(expr: &Expr, refs: &HashMap<ByteSpan, DefId>) -> Option<DefId> {
    match &expr.kind {
        ExprKind::Identifier(_) => refs.get(&expr.span).copied(),
        ExprKind::Paren(inner) => root_target(inner, refs),
        ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => {
            root_target(object, refs)
        }
        ExprKind::Unary {
            op: UnaryOp::Dereference,
            operand,
        } => root_target(operand, refs),
        _ => None,
    }
}

impl Rules<'_> {
    pub(super) fn apply_mutex_rank(&mut self, args: &[Expr], span: ByteSpan) {
        let Some(id) = args.first().and_then(|arg| self.root_var_def(arg)) else {
            self.report(
                "E0453",
                "mutex rank requires a mutex variable as its first argument".to_owned(),
                span,
                "pass a mutex variable to `mutex_rank(mutex, rank)`",
            );
            return;
        };
        let Some(rank) = args.get(1).and_then(rank_literal) else {
            self.report(
                "E0453",
                "mutex rank must be a non-negative integer literal".to_owned(),
                span,
                "pass a constant non-negative rank to `mutex_rank(mutex, rank)`",
            );
            return;
        };
        if let Some(recorded) = self.index.lock_ranks.get(&id).copied()
            && recorded != rank
        {
            self.report(
                "E0453",
                "mutex rank conflicts with an earlier declaration".to_owned(),
                span,
                "assign each mutex exactly one rank so lock order is total",
            );
        }
    }

    pub(super) fn check_lock_order(&mut self, key: Option<DefId>, state: &State, span: ByteSpan) {
        let Some(acquired) = key else {
            return;
        };
        let acquired_rank = self.index.lock_ranks.get(&acquired).copied();
        for (held_key, depth) in &state.locks {
            if *depth == 0 || *held_key == key {
                continue;
            }
            let Some(held) = *held_key else {
                continue;
            };
            let held_rank = self.index.lock_ranks.get(&held).copied();
            if held_rank.is_none() && acquired_rank.is_none() {
                continue;
            }
            let held_name = self.def_name(held);
            let acquired_name = self.def_name(acquired);
            let (Some(held_rank), Some(acquired_rank)) = (held_rank, acquired_rank) else {
                let missing = if held_rank.is_none() {
                    format!(
                        "lock order unproven: acquiring `{acquired_name}` while holding unranked `{held_name}`"
                    )
                } else {
                    format!(
                        "lock order unproven: acquiring unranked `{acquired_name}` while holding `{held_name}`"
                    )
                };
                self.report(
                    "E0453",
                    missing,
                    span,
                    "declare ranks for every mutex that overlaps in a lock set with `mutex_rank`",
                );
                return;
            };
            if held_rank < acquired_rank {
                continue;
            }
            self.report(
                "E0453",
                format!(
                    "lock order violation: acquiring `{acquired_name}` (rank {acquired_rank}) while holding `{held_name}` (rank {held_rank})"
                ),
                span,
                "acquire mutexes in strictly increasing rank order or fix the ranks passed to `mutex_rank`",
            );
            return;
        }
    }
}
