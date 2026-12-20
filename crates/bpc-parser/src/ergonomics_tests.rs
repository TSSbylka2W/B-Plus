use crate::ast::{ExprKind, ItemKind, StmtKind};
use crate::parse_program;

fn parse_ok(source: &str) -> crate::ast::Program {
    match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    }
}

fn first_function(program: &crate::ast::Program) -> &crate::ast::FunctionItem {
    program
        .items()
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Function(function) => Some(function),
            _ => None,
        })
        .expect("function")
}

#[test]
fn guard_desugars_to_negated_if() {
    let program = parse_ok(
        "fn at(xs: [3]i64, i: i64) -> i64 { guard (i >= 0 && i < len(xs)) else { return -1 } return xs[i] }",
    );
    let body = &first_function(&program).body;
    let StmtKind::Expr(expr) = &body.statements[0].kind else {
        panic!("expected expression statement");
    };
    let ExprKind::If {
        condition,
        then_branch,
        else_branch,
    } = &expr.kind
    else {
        panic!("expected if expression");
    };
    assert!(matches!(condition.kind, ExprKind::Unary { .. }));
    assert!(matches!(
        then_branch.statements[0].kind,
        StmtKind::Expr(ref inner) if matches!(inner.kind, ExprKind::Return(_))
    ));
    assert!(else_branch.is_none());
}

#[test]
fn guard_accepts_plain_condition_and_semicolon() {
    let program = parse_ok("fn halt(x: i64) -> i64 { guard x > 0 else { return 0 }; return x }");
    let body = &first_function(&program).body;
    assert_eq!(body.statements.len(), 2);
}

#[test]
fn struct_literals_allow_newline_and_semicolon_separators() {
    let program = parse_ok(
        "struct Inner { x: i64 y: i64 }\nfn main() {\n let a = Inner { x: 1\n y: 2 }\n let b = Inner { x: 3; y: 4 }\n print_i64(a.x + b.y)\n}",
    );
    let body = &first_function(&program).body;
    let StmtKind::Let(first) = &body.statements[0].kind else {
        panic!("expected let");
    };
    let Some(init) = &first.init else {
        panic!("expected initializer");
    };
    let ExprKind::StructLiteral { fields, .. } = &init.kind else {
        panic!("expected struct literal");
    };
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].name, "x");
    assert_eq!(fields[1].name, "y");
}

#[test]
fn struct_literals_allow_one_line_space_separators() {
    let program =
        parse_ok("struct Inner { x: i64 y: i64 } fn main() { let a = Inner { x: 1 y: 2 } }");
    let body = &first_function(&program).body;
    let StmtKind::Let(first) = &body.statements[0].kind else {
        panic!("expected let");
    };
    let Some(init) = &first.init else {
        panic!("expected initializer");
    };
    let ExprKind::StructLiteral { fields, .. } = &init.kind else {
        panic!("expected struct literal");
    };
    assert_eq!(fields.len(), 2);
}

#[test]
fn struct_literals_still_reject_empty_field_value() {
    assert!(
        parse_program(
            "struct Inner { x: i64 y: i64 } fn main() { let a = Inner { x: y: 2 } }",
            "test.bplus"
        )
        .is_err()
    );
}
