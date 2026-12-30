use super::{Stmt, Expr, StmtKind, ExprKind, AssignOp};
pub fn pipeline_property_value(statement: &Stmt) -> Option<(&str, &Expr)> {
    let StmtKind::Expr(expr) = &statement.kind else {
        return None;
    };
    let ExprKind::Assign { target, op, value } = &expr.kind else {
        return None;
    };
    if *op != AssignOp::Assign {
        return None;
    }
    let ExprKind::Identifier(name) = &target.kind else {
        return None;
    };
    Some((name.as_str(), value))
}
