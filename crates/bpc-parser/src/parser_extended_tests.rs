use crate::ast::{ContractKind, ItemKind, Program, StmtKind};
use crate::parse_program;

fn parse_ok(source: &str) -> Program {
    match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    }
}

fn first_function(program: &Program) -> &crate::ast::FunctionItem {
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
fn parses_contract_clauses_after_return_type() {
    let program = parse_ok(
        "fn f(n: i64) -> i64 requires(n > 0) ensures(result > 0) decreases(n) { return n }",
    );
    let function = first_function(&program);
    let kinds: Vec<ContractKind> = function.clauses.iter().map(|clause| clause.kind).collect();
    assert_eq!(
        kinds,
        vec![
            ContractKind::Requires,
            ContractKind::Ensures,
            ContractKind::Decreases
        ]
    );
}

#[test]
fn parses_void_function_with_contract() {
    let program = parse_ok("fn need(x: i64) requires(x > 0) { }");
    let function = first_function(&program);
    assert_eq!(function.clauses.len(), 1);
    assert_eq!(function.clauses[0].kind, ContractKind::Requires);
}

#[test]
fn parses_pure_keyword_as_attribute() {
    let program = parse_ok("pure fn add(a: i64, b: i64) -> i64 { return a + b }");
    let function = first_function(&program);
    assert!(
        function
            .attributes
            .iter()
            .any(|attribute| attribute.name == "pure")
    );
}

#[test]
fn parses_when_expression_into_nested_if() {
    use crate::ast::{ExprKind, StmtKind};
    let program =
        parse_ok("fn classify(x: i64) -> i64 { return when { x < 0 => -1, x == 0 => 0, _ => 1 } }");
    let engine = first_function(&program);
    let StmtKind::Expr(ret) = &engine.body.statements[0].kind else {
        panic!("expected return");
    };
    let ExprKind::Return(Some(value)) = &ret.kind else {
        panic!("expected return value");
    };
    let ExprKind::If { else_branch, .. } = &value.kind else {
        panic!("expected if");
    };
    let Some(inner) = else_branch else {
        panic!("expected chained else");
    };
    assert!(matches!(inner.kind, ExprKind::If { .. }));
}

#[test]
fn rejects_when_without_fallback_arm() {
    let error = parse_program("fn main() { let x = when { 1 < 2 => 3 } }", "test.bplus")
        .expect_err("missing fallback must fail");
    assert_eq!(error.diagnostics()[0].id(), "E0335");
    let early = parse_program(
        "fn main() { let x = when { _ => 1, 1 < 2 => 3 } }",
        "test.bplus",
    )
    .expect_err("wildcard before last arm must fail");
    assert_eq!(early.diagnostics()[0].id(), "E0335");
}

#[test]
fn parses_forbid_unsafe_inner_attributes() {
    let program = parse_ok("#![forbid(unsafe)] fn main() { }");
    assert!(program.forbid_unsafe());
    let program = parse_ok("#![forbid(unsafe_code)] fn main() { }");
    assert!(program.forbid_unsafe());
    let program = parse_ok("fn main() { }");
    assert!(!program.forbid_unsafe());
}

#[test]
fn rejects_unknown_forbidden_lint() {
    assert!(parse_program("#![forbid(bogus)] fn main() { }", "test.bplus").is_err());
}

#[test]
fn parses_async_fn_and_await_forms() {
    let program = parse_ok(
        "async fn fetch(x: i64) -> i64 { return await compute(x) } fn compute(x: i64) -> i64 { return x } async fn main() { let a: i64 = fetch(1).await print_i64(a) }",
    );
    let function = first_function(&program);
    assert!(
        function
            .attributes
            .iter()
            .any(|attribute| attribute.name == "async")
    );
    assert!(parse_program("fn main() { let a: i64 = await 1 }", "test.bplus").is_err());
    assert!(parse_program("fn main() { let a: i64 = x.await }", "test.bplus").is_err());
}

#[test]
fn folds_comptime_function_calls() {
    use crate::ast::{ExprKind, Literal, StmtKind};
    let program = parse_ok(
        "comptime fn double(x: i64) -> i64 { return x * 2 } fn main() { print_i64(double(21)) }",
    );
    assert!(
        first_function(&program)
            .attributes
            .iter()
            .any(|attribute| attribute.name == "comptime")
    );
    let main = program
        .items()
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Function(function) if function.name == "main" => Some(function),
            _ => None,
        })
        .expect("main");
    let StmtKind::Expr(call) = &main.body.statements[0].kind else {
        panic!("expected call statement");
    };
    let ExprKind::Call { args, .. } = &call.kind else {
        panic!("expected call expression");
    };
    let ExprKind::Literal(Literal::Int(text)) = &args[0].kind else {
        panic!("expected folded literal");
    };
    assert_eq!(text, "42");
}

#[test]
fn aligned_local_survives_module_loader_monomorphization() {
    let source = "fn work() -> i64 {\n\
        let buf: Aligned<64, [4]i64> = [1, 2, 3, 4]\n\
        return buf[0]\n\
        }\n\
        fn main() { print_i64(work()) }";
    let program = crate::load_program(source, "test.bplus").expect("load program");
    let work = program
        .items()
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Function(function) if function.name == "work" => Some(function),
            _ => None,
        })
        .expect("work");
    let StmtKind::Let(let_stmt) = &work.body.statements[0].kind else {
        panic!("expected let");
    };
    let ty = let_stmt.ty.as_ref().expect("annotated type");
    assert_eq!(ty.render(), "Aligned<64, [4]i64>");
}

#[test]
fn parses_field_view_and_view_pointer_types() {
    let source = "field Header : Bytes<8> { kind: u16 @ 0, len: u32 @ 2 } fn read(header: view Header) -> u32 { return (*header).len }";
    let program = parse_ok(source);
    let ItemKind::Struct(item) = &program.items()[0].kind else {
        panic!("expected field view as struct item");
    };
    assert_eq!(item.name, "Header");
    assert!(item.is_view);
    assert_eq!(item.attributes[0].name, "field");
    assert_eq!(item.attributes[0].arg.as_deref(), Some("8"));
    assert_eq!(item.fields.len(), 2);
    assert_eq!(item.fields[0].offset, Some(0));
    assert_eq!(item.fields[1].offset, Some(2));
    let ItemKind::Function(function) = &program.items()[1].kind else {
        panic!("expected function");
    };
    assert!(matches!(
        function.params[0].ty,
        crate::ast::TypeExpr::Pointer(_)
    ));
}
