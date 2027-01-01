use super::{AssignOp, Expr, ExprKind, Stmt, StmtKind};
pub fn pipeline_property_value(statement: &Stmt) -> Option<&Expr> {
    let StmtKind::Expr(expr) = &statement.kind else {
        return None;
    };
    let ExprKind::Assign { target, op, value } = &expr.kind else {
        return None;
    };
    (*op == AssignOp::Assign && matches!(&target.kind, ExprKind::Identifier(_))).then_some(value)
}
