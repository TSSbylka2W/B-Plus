use crate::plan_graph::PlanGraph;
use bpc_parser::ast::{Expr, ExprKind, Literal, UnaryOp};

pub(super) fn timeout_literal(expr: &Expr) -> Option<i64> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => text.replace('_', "").parse().ok(),
        ExprKind::Paren(inner) => timeout_literal(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => timeout_literal(operand).and_then(i64::checked_neg),
        _ => None,
    }
}

pub(super) fn handler_reachability(graph: &PlanGraph, event: &str) -> (bool, bool) {
    let mut handled_any = false;
    let mut handled_reachable = false;
    for state in &graph.states {
        for transition in &state.transitions {
            if transition.event == event {
                handled_any = true;
                handled_reachable |= state.reachable;
            }
        }
    }
    (handled_any, handled_reachable)
}
