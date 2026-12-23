use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, Literal, TypeExpr, UnaryOp};
use bpc_parser::parse_program;

pub use crate::render::render_expr;

#[must_use]
pub fn span() -> ByteSpan {
    ByteSpan::saturating_new(0, 0)
}

#[must_use]
pub fn ident(name: &str) -> Expr {
    Expr::new(ExprKind::Identifier(name.to_owned()), span())
}

#[must_use]
pub fn integer(value: i64) -> Expr {
    Expr::new(ExprKind::Literal(Literal::Int(value.to_string())), span())
}

#[must_use]
pub fn binary(op: BinaryOp, left: Expr, right: Expr) -> Expr {
    Expr::new(
        ExprKind::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        span(),
    )
}

#[must_use]
pub fn unary(op: UnaryOp, operand: Expr) -> Expr {
    Expr::new(
        ExprKind::Unary {
            op,
            operand: Box::new(operand),
        },
        span(),
    )
}

#[must_use]
pub fn call(callee: Expr, args: Vec<Expr>) -> Expr {
    Expr::new(
        ExprKind::Call {
            callee: Box::new(callee),
            args,
        },
        span(),
    )
}

#[must_use]
pub fn strip(expr: &Expr) -> &Expr {
    let mut current = expr;
    while let ExprKind::Paren(inner) = &current.kind {
        current = inner;
    }
    current
}

#[must_use]
pub fn render_type(ty: &TypeExpr) -> String {
    ty.render()
}

pub fn parse_expr_text(text: &str) -> Option<Expr> {
    let source = format!("fn __synth_probe(x: i64) -> i64 ensures({text}) {{ return x }}");
    let program = parse_program(&source, "synth-probe.bplus").ok()?;
    let item = program.items().first()?;
    let bpc_parser::ast::ItemKind::Function(function) = &item.kind else {
        return None;
    };
    let clause = function.clauses.first()?;
    Some(clause.expr.clone())
}
