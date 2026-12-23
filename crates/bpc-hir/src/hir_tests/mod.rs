mod top_tests;

use crate::{
    HirExprKind, HirFunction, HirFunctionKind, HirLiteral, HirPattern, HirProgram, HirStmtKind,
};
use bpc_parser::parse_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::{IntKind, Ty, check_program};

pub fn lower_source(source: &str) -> HirProgram {
    let program = match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    };
    let resolution = match resolve_program(&program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match check_program(&program, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("typecheck failed: {:?}", error.diagnostics()),
    };
    match crate::lower_program(&program, &resolution, &checked, "test.bplus") {
        Ok(hir) => hir,
        Err(error) => panic!("hir failed: {:?}", error.diagnostics()),
    }
}

pub fn function<'a>(program: &'a HirProgram, name: &str) -> &'a HirFunction {
    program
        .functions
        .iter()
        .find(|function| function.name == name)
        .expect("function")
}

#[test]
fn lowers_functions_locals_and_builtins() {
    let program = lower_source(
        "fn add(a: i64, b: i64) -> i64 {\n let sum = a + b\n return sum\n}\nfn main() { let x: i32 = 7 print_i64(0) }",
    );
    assert_eq!(program.functions.len(), 138);
    assert_eq!(
        function(&program, "print").kind,
        HirFunctionKind::Builtin(crate::BuiltinFunction::Print)
    );
    assert_eq!(
        function(&program, "print_i64").kind,
        HirFunctionKind::Builtin(crate::BuiltinFunction::PrintI64)
    );
    assert_eq!(
        function(&program, "len").kind,
        HirFunctionKind::Builtin(crate::BuiltinFunction::Len)
    );
    assert_eq!(
        function(&program, "strlen").kind,
        HirFunctionKind::Builtin(crate::BuiltinFunction::Strlen)
    );
    assert_eq!(
        function(&program, "print_bool").kind,
        HirFunctionKind::Builtin(crate::BuiltinFunction::PrintBool)
    );
    let add = function(&program, "add");
    assert_eq!(add.return_type, Ty::Int(IntKind::I64));
    assert_eq!(add.params.len(), 2);
    assert_eq!(add.locals.len(), 3);
    assert_eq!(add.locals[0].name, "a");
    assert_eq!(add.locals[2].name, "sum");
    assert_eq!(add.body.statements.len(), 2);
    let HirStmtKind::Let { local, init } = &add.body.statements[0].kind else {
        panic!("expected let statement");
    };
    assert_eq!(add.locals[local.index()].name, "sum");
    let init = init.as_ref().expect("initializer");
    assert!(matches!(init.kind, HirExprKind::Binary { .. }));
    assert_eq!(init.ty, Ty::Int(IntKind::I64));
    let main = function(&program, "main");
    assert_eq!(main.locals[0].name, "x");
    assert_eq!(main.locals[0].ty, Ty::Int(IntKind::I32));
}

#[test]
fn lowers_aggregates_members_and_casts() {
    let program = lower_source(
        "struct Point { x: i64 y: i64 }\nenum Color { Red, Green }\nfn make() -> Point { let p = Point { y: 2, x: 1 } return p }\nfn main() {\n let c = Color.Green\n let arr = [1, 2, 3]\n let n = make().x + arr[1]\n let f = n as i32\n print(\"ok\")\n}",
    );
    let make = function(&program, "make");
    let HirStmtKind::Let { init, .. } = &make.body.statements[0].kind else {
        panic!("expected let");
    };
    let Some(HirExprKind::Struct { struct_id, fields }) = init.as_ref().map(|expr| &expr.kind)
    else {
        panic!("expected struct literal");
    };
    assert_eq!(*struct_id, crate::StructId::new(0));
    assert_eq!(fields[0].index, 1);
    assert_eq!(fields[1].index, 0);
    assert_eq!(
        fields[0].value.kind,
        HirExprKind::Literal(HirLiteral::Int {
            value: 2,
            text: "2".to_owned()
        })
    );
    let main = function(&program, "main");
    let HirStmtKind::Let { init, .. } = &main.body.statements[0].kind else {
        panic!("expected let");
    };
    assert_eq!(
        init.as_ref().map(|expr| &expr.kind),
        Some(&HirExprKind::EnumVariant {
            enum_id: crate::EnumId::new(0),
            variant: 1
        })
    );
    let HirStmtKind::Let { init, .. } = &main.body.statements[1].kind else {
        panic!("expected let");
    };
    assert!(matches!(
        init.as_ref().map(|expr| &expr.kind),
        Some(HirExprKind::Array(elements)) if elements.len() == 3
    ));
    let HirStmtKind::Let { init, .. } = &main.body.statements[2].kind else {
        panic!("expected let");
    };
    let Some(HirExprKind::Binary { left, right, .. }) = init.as_ref().map(|expr| &expr.kind) else {
        panic!("expected binary expression");
    };
    let HirExprKind::Field {
        object,
        index: Some(0),
        ..
    } = &left.kind
    else {
        panic!("expected field access");
    };
    let HirExprKind::Call { callee, .. } = &object.kind else {
        panic!("expected call");
    };
    assert_eq!(
        callee.kind,
        HirExprKind::Function(function(&program, "make").id)
    );
    assert!(matches!(right.kind, HirExprKind::Index { .. }));
    let HirStmtKind::Let { init, .. } = &main.body.statements[3].kind else {
        panic!("expected let");
    };
    assert!(matches!(
        init.as_ref().map(|expr| &expr.kind),
        Some(HirExprKind::Cast {
            target: Ty::Int(IntKind::I32),
            ..
        })
    ));
}

#[test]
fn lowers_control_flow_and_patterns() {
    let program = lower_source(
        "fn classify(v: i64) -> i64 {\n match v {\n  0 => { return 10 }\n  n => { return n + 1 }\n }\n}\nfn main() {\n var total = 0\n for i in 0..10 { total += i }\n for j = 0; j < 3; j += 1 { total += j }\n while total > 0 { total -= 1 }\n if total == 0 { print(\"zero\") } else { print(\"no\") }\n}",
    );
    let classify = function(&program, "classify");
    let Some(HirExprKind::Match { arms, .. }) =
        classify.body.statements.last().and_then(|s| match &s.kind {
            HirStmtKind::Expr(expr) => Some(&expr.kind),
            _ => None,
        })
    else {
        panic!("expected match expression");
    };
    assert_eq!(arms.len(), 2);
    assert!(matches!(
        &arms[0].pattern,
        HirPattern::Literal(HirLiteral::Int { value: 0, .. })
    ));
    let HirPattern::Binding(binding) = &arms[1].pattern else {
        panic!("expected binding pattern");
    };
    assert_eq!(classify.locals[binding.index()].name, "n");
    let main = function(&program, "main");
    assert!(matches!(
        main.body.statements[1].kind,
        HirStmtKind::ForRange {
            inclusive: false,
            ..
        }
    ));
    let HirStmtKind::ForC {
        init, condition, ..
    } = &main.body.statements[2].kind
    else {
        panic!("expected c-style for");
    };
    let HirStmtKind::Let { local, init } = &init.kind else {
        panic!("expected implicit loop local");
    };
    assert_eq!(main.locals[local.index()].name, "j");
    assert!(main.locals[local.index()].mutable);
    assert!(init.is_some());
    assert!(matches!(condition.kind, HirExprKind::Binary { .. }));
    assert!(matches!(
        main.body.statements[3].kind,
        HirStmtKind::While { .. }
    ));
    let HirStmtKind::Expr(if_expr) = &main.body.statements[4].kind else {
        panic!("expected if expression");
    };
    assert!(matches!(
        &if_expr.kind,
        HirExprKind::If {
            else_branch: Some(_),
            ..
        }
    ));
}

#[test]
fn rewrites_string_operators_to_builtin_calls() {
    let program = lower_source(
        "fn check(a: string, b: string) -> bool {\n let c: string = a + b\n return c == b\n}\nfn main() { print_bool(check(\"ab\", \"b\")) }",
    );
    let check = function(&program, "check");
    let Some(HirStmtKind::Let {
        init: Some(concat), ..
    }) = check
        .body
        .statements
        .first()
        .map(|statement| &statement.kind)
    else {
        panic!("expected concat let");
    };
    let HirExprKind::Call { callee, args } = &concat.kind else {
        panic!("expected concat call");
    };
    assert!(matches!(
        callee.kind,
        HirExprKind::Function(id)
            if program.functions[id.index()].kind
                == HirFunctionKind::Builtin(crate::BuiltinFunction::StrConcat)
    ));
    assert_eq!(args.len(), 2);
    let Some(HirStmtKind::Expr(ret)) = check.body.statements.get(1).map(|stmt| &stmt.kind) else {
        panic!("expected return");
    };
    let HirExprKind::Return(Some(compare)) = &ret.kind else {
        panic!("expected return value");
    };
    let HirExprKind::Binary { op, left, right } = &compare.kind else {
        panic!("expected comparison");
    };
    assert_eq!(*op, bpc_parser::ast::BinaryOp::Equal);
    assert!(matches!(
        right.kind,
        HirExprKind::Literal(HirLiteral::Int { value: 0, .. })
    ));
    let HirExprKind::Call { callee, .. } = &left.kind else {
        panic!("expected strcmp call");
    };
    assert!(matches!(
        callee.kind,
        HirExprKind::Function(id)
            if program.functions[id.index()].kind
                == HirFunctionKind::Builtin(crate::BuiltinFunction::Strcmp)
    ));
}
