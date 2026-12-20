use crate::ast::{BinaryOp, Expr, ExprKind, ItemKind};
use crate::parse_program;

fn parse_expr(source: &str) -> Expr {
    let wrapped = format!("fn probe() -> i64 {{ return {source}; }}");
    let program = match parse_program(&wrapped, "pipe.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    };
    let ItemKind::Function(function) = &program.items()[0].kind else {
        panic!("expected function");
    };
    let statement = &function.body.statements[0];
    let crate::ast::StmtKind::Expr(Expr {
        kind: ExprKind::Return(Some(expr)),
        ..
    }) = &statement.kind
    else {
        panic!("expected return expression");
    };
    (**expr).clone()
}

fn call_parts(expr: &Expr) -> (&Expr, Vec<&Expr>) {
    let ExprKind::Call { callee, args } = &expr.kind else {
        panic!("expected call, got {:?}", expr.kind);
    };
    (callee, args.iter().collect())
}

#[test]
fn pipes_value_into_bare_callee() {
    let expr = parse_expr("x ~> f");
    let (callee, args) = call_parts(&expr);
    assert!(matches!(&callee.kind, ExprKind::Identifier(name) if name == "f"));
    assert_eq!(args.len(), 1);
    assert!(matches!(&args[0].kind, ExprKind::Identifier(name) if name == "x"));
}

#[test]
fn pipes_value_as_first_argument_of_call() {
    let expr = parse_expr("x ~> f(y, z)");
    let (callee, args) = call_parts(&expr);
    assert!(matches!(&callee.kind, ExprKind::Identifier(name) if name == "f"));
    assert_eq!(args.len(), 3);
    assert!(matches!(&args[0].kind, ExprKind::Identifier(name) if name == "x"));
    assert!(matches!(&args[1].kind, ExprKind::Identifier(name) if name == "y"));
    assert!(matches!(&args[2].kind, ExprKind::Identifier(name) if name == "z"));
}

#[test]
fn pipes_chain_left_to_right() {
    let expr = parse_expr("x ~> f(a) ~> g");
    let (callee, args) = call_parts(&expr);
    assert!(matches!(&callee.kind, ExprKind::Identifier(name) if name == "g"));
    assert_eq!(args.len(), 1);
    let (inner_callee, inner_args) = call_parts(args[0]);
    assert!(matches!(&inner_callee.kind, ExprKind::Identifier(name) if name == "f"));
    assert_eq!(inner_args.len(), 2);
}

#[test]
fn pipe_has_lower_precedence_than_binary_operators() {
    let expr = parse_expr("a + b * c ~> f");
    let (callee, args) = call_parts(&expr);
    assert!(matches!(&callee.kind, ExprKind::Identifier(name) if name == "f"));
    let ExprKind::Binary { op, left, right } = &args[0].kind else {
        panic!("expected binary argument");
    };
    assert_eq!(*op, BinaryOp::Add);
    assert!(matches!(&left.kind, ExprKind::Identifier(name) if name == "a"));
    assert!(matches!(
        &right.kind,
        ExprKind::Binary {
            op: BinaryOp::Multiply,
            ..
        }
    ));
}

#[test]
fn pipe_rejects_non_callable_rhs() {
    let error = parse_program("fn main() { let x = 1 ~> (1 + 2); }", "bad_pipe.bplus")
        .expect_err("must reject non-callable rhs");
    assert!(error.diagnostics().iter().any(|diagnostic| {
        diagnostic.id() == "E0001" && diagnostic.message().contains("right-hand side of `~>`")
    }));
}
