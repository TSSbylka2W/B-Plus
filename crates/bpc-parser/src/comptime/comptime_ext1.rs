use super::{Expr, ExprKind, Literal};
pub fn int_literal(value: i128, span: bpc_diagnostics::ByteSpan) -> Expr {
    if value >= 0 {
        return Expr::new(ExprKind::Literal(Literal::Int(value.to_string())), span);
    }
    Expr::new(
        ExprKind::Unary {
            op: crate::ast::UnaryOp::Negate,
            operand: Box::new(Expr::new(
                ExprKind::Literal(Literal::Int(value.unsigned_abs().to_string())),
                span,
            )),
        },
        span,
    )
}
