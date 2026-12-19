use crate::ast::{Expr, ExprKind, FunctionItem, ItemKind, Program, StmtKind};
use crate::load_program;

fn expect_ok(source: &str) -> Program {
    match load_program(source, "closures_test.bplus") {
        Ok(program) => program,
        Err(errors) => panic!("load failed: {errors:?}"),
    }
}

fn expect_e0001(source: &str) -> String {
    let Err(errors) = load_program(source, "closures_test.bplus") else {
        panic!("expected a closure error");
    };
    let first = errors.first().expect("diagnostic");
    assert_eq!(first.id(), "E0001");
    first.message().to_owned()
}

fn function<'a>(program: &'a Program, name: &str) -> &'a FunctionItem {
    program
        .items()
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Function(function) if function.name == name => Some(function),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing function `{name}`"))
}

fn has_call(expr: &Expr, target: &str, argc: usize) -> bool {
    match &expr.kind {
        ExprKind::Call { callee, args } => {
            let direct = matches!(
                &callee.kind,
                ExprKind::Identifier(name) if name == target
            ) && args.len() == argc;
            direct
                || has_call(callee, target, argc)
                || args.iter().any(|arg| has_call(arg, target, argc))
        }
        ExprKind::Binary { left, right, .. } => {
            has_call(left, target, argc) || has_call(right, target, argc)
        }
        ExprKind::Paren(inner) | ExprKind::Unary { operand: inner, .. } => {
            has_call(inner, target, argc)
        }
        _ => false,
    }
}

fn main_calls(program: &Program, target: &str, argc: usize) -> usize {
    let main = function(program, "main");
    main.body
        .statements
        .iter()
        .filter(|statement| match &statement.kind {
            StmtKind::Expr(expr) => has_call(expr, target, argc),
            _ => false,
        })
        .count()
}

#[test]
fn move_closure_snapshots_capture_and_appends_parameter() {
    let source = "fn main() {\n    var offset: i64 = 10\n    let add = move |x: i64| x + offset\n    offset = 100\n    print_i64(add(5))\n}\n";
    let program = expect_ok(source);
    let lifted = function(&program, "__bpc_move_closure_0");
    let names: Vec<&str> = lifted
        .params
        .iter()
        .map(|param| param.name.as_str())
        .collect();
    assert_eq!(names, ["x", "offset"]);
    let main = function(&program, "main");
    assert!(main.body.statements.iter().any(|statement| matches!(
        &statement.kind,
        StmtKind::Let(let_stmt) if let_stmt.name == "__bpc_cap_0"
    )));
    assert_eq!(main_calls(&program, "__bpc_move_closure_0", 2), 1);
}

#[test]
fn move_closure_alias_rewrites_to_direct_call() {
    let source = "fn main() {\n    var offset: i64 = 10\n    let add = move |x: i64| x + offset\n    let alias = add\n    print_i64(alias(5))\n}\n";
    let program = expect_ok(source);
    let main = function(&program, "main");
    assert!(!main.body.statements.iter().any(|statement| matches!(
        &statement.kind,
        StmtKind::Let(let_stmt) if let_stmt.name == "alias"
    )));
    assert_eq!(main_calls(&program, "__bpc_move_closure_0", 2), 1);
}

#[test]
fn move_closure_passed_to_user_function_is_specialized() {
    let source = "fn apply(f: fn(i64) -> i64, x: i64) -> i64 {\n    return f(x)\n}\nfn main() {\n    var factor: i64 = 3\n    print_i64(apply(move |x: i64| x * factor, 4))\n}\n";
    let program = expect_ok(source);
    let specialized = program
        .items()
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Function(function) if function.name.starts_with("__bpc_closure_special_") => {
                Some(function)
            }
            _ => None,
        })
        .expect("specialized function");
    let spec_name = specialized.name.clone();
    let names: Vec<&str> = specialized
        .params
        .iter()
        .map(|param| param.name.as_str())
        .collect();
    assert_eq!(names.len(), 2);
    assert!(names[0].starts_with("__bpc_cap_"), "{names:?}");
    assert_eq!(names[1], "x");
    let apply = function(&program, "apply");
    let original: Vec<&str> = apply
        .params
        .iter()
        .map(|param| param.name.as_str())
        .collect();
    assert_eq!(original, ["f", "x"]);
    assert_eq!(main_calls(&program, &spec_name, 2), 1);
}

#[test]
fn escaping_capturing_closure_is_rejected() {
    let source = "fn main() {\n    let base: i64 = 1\n    let f = move || base\n    return f\n}\n";
    let message = expect_e0001(source);
    assert!(message.contains("can only be called directly"), "{message}");
}

#[test]
fn generic_callee_with_capturing_closure_is_rejected() {
    let source = "fn apply<T>(f: fn(T) -> T, x: T) -> T {\n    return f(x)\n}\nfn main() {\n    let base: i64 = 1\n    print_i64(apply(move |x: i64| x + base, 2))\n}\n";
    let message = expect_e0001(source);
    assert!(message.contains("generic function `apply`"), "{message}");
}

#[test]
fn non_move_closure_is_left_for_resolver_rejection() {
    let source = "fn main() {\n    let base: i64 = 1\n    let f = |x: i64| x + base\n    print_i64(f(2))\n}\n";
    let program = expect_ok(source);
    assert!(program.items().iter().all(|item| match &item.kind {
        ItemKind::Function(function) => !function.name.starts_with("__bpc_move_closure_"),
        _ => true,
    }));
    assert!(program.items().iter().any(|item| matches!(
        &item.kind,
        ItemKind::Function(function) if function.name == "__bpc_closure_0"
    )));
}
