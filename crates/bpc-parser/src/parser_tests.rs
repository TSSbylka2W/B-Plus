use crate::ast::{ExprKind, ItemKind, StateMember, StmtKind};
use crate::parse_program;

fn parse_ok(source: &str) -> crate::ast::Program {
    match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    }
}

#[test]
fn parses_function_with_params_and_return() {
    let program = parse_ok("fn add(a: i64, b: i64) -> i64 { return a + b; }");
    let item = &program.items()[0];
    match &item.kind {
        ItemKind::Function(function) => {
            assert_eq!(function.name, "add");
            assert_eq!(function.params.len(), 2);
            assert_eq!(function.body.statements.len(), 1);
        }
        other => panic!("unexpected item: {other:?}"),
    }
}

#[test]
fn parses_if_else_and_for_loops() {
    let source = "fn main() { for i = 1; i <= 15; i = i + 1 { if i % 15 == 0 { print(\"x\"); } else if i % 3 == 0 { print(\"f\"); } else { print_i64(i); } } for x in 0..=4 { print_i64(x) } }";
    let program = parse_ok(source);
    let ItemKind::Function(function) = &program.items()[0].kind else {
        panic!("expected function");
    };
    assert!(matches!(
        function.body.statements[0].kind,
        StmtKind::ForC(_)
    ));
    assert!(matches!(
        function.body.statements[1].kind,
        StmtKind::ForRange(_)
    ));
}

#[test]
fn parses_struct_enum_match_and_literals() {
    let source = "struct Point { x: i64, y: i64 }\nenum Color { Red, Green, Blue }\nfn score(c: Color) -> i64 { match c { Color.Red => { return 10 } _ => { return 0 } } }\nfn main() { let p: Point = Point { y: 7, x: 3 }; print_i64(p.x + p.y); var xs: [4]i64 = [3, 1, 4, 2]; print_i64(xs[0]) }";
    let program = parse_ok(source);
    assert_eq!(program.items().len(), 4);
    let ItemKind::Function(main) = &program.items()[3].kind else {
        panic!("expected main");
    };
    let first = &main.body.statements[0];
    let StmtKind::Let(let_stmt) = &first.kind else {
        panic!("expected let");
    };
    let init = let_stmt.init.as_ref().expect("initializer");
    assert!(matches!(init.kind, ExprKind::StructLiteral { .. }));
}

#[test]
fn parses_reference_types_and_address_of() {
    use crate::ast::{TypeExpr, UnaryOp};
    let source = "fn bump(p: &mut i64) -> i64 { return *p }\nfn peek(q: ref i64) -> i64 { return *q }\nfn main() { var x: i64 = 1; bump(&mut x) }";
    let program = parse_ok(source);
    let ItemKind::Function(bump) = &program.items()[0].kind else {
        panic!("expected bump");
    };
    assert_eq!(
        bump.params[0].ty,
        TypeExpr::MutableReference(Box::new(TypeExpr::Named("i64".to_owned())))
    );
    let ItemKind::Function(peek) = &program.items()[1].kind else {
        panic!("expected peek");
    };
    assert_eq!(
        peek.params[0].ty,
        TypeExpr::Reference(Box::new(TypeExpr::Named("i64".to_owned())))
    );
    let ItemKind::Function(main) = &program.items()[2].kind else {
        panic!("expected main");
    };
    let StmtKind::Expr(call) = &main.body.statements[1].kind else {
        panic!("expected call statement");
    };
    let ExprKind::Call { args, .. } = &call.kind else {
        panic!("expected call");
    };
    let ExprKind::Unary { op, .. } = &args[0].kind else {
        panic!("expected unary argument");
    };
    assert_eq!(*op, UnaryOp::MutableReference);
}

#[test]
fn parses_plan_state_machine() {
    let source = "state Locked {\n var attempts = 0\n entry { print(\"locked\") }\n on open [attempts < 2] -> Opened { attempts += 1 }\n always -> Locked\n}\nentry main { print(\"start\") }\nfire open\n";
    let program = parse_ok(source);
    assert_eq!(program.items().len(), 3);
    let ItemKind::State(state) = &program.items()[0].kind else {
        panic!("expected state");
    };
    assert_eq!(state.name, "Locked");
    assert_eq!(state.members.len(), 4);
}

#[test]
fn parses_import_items() {
    let program = parse_ok("import \"lib/math.bplus\";\nimport \"other.bplus\"\nfn main() {}");
    assert_eq!(program.items().len(), 3);
    match &program.items()[0].kind {
        ItemKind::Import(import) => assert_eq!(import.path, "lib/math.bplus"),
        other => panic!("unexpected item: {other:?}"),
    }
    match &program.items()[1].kind {
        ItemKind::Import(import) => assert_eq!(import.path, "other.bplus"),
        other => panic!("unexpected item: {other:?}"),
    }
    let error = parse_program("import missing\nfn main() {}", "test.bplus")
        .expect_err("path must be quoted");
    assert_eq!(error.diagnostics()[0].id(), "E0001");
}

#[test]
fn reports_diagnostic_with_help() {
    let error = parse_program("fn main( { }", "bad.bplus").expect_err("must fail");
    let first = error.diagnostics().first().expect("diagnostic");
    assert_eq!(first.id(), "E0001");
    assert!(first.help().is_some());
    assert!(first.span().is_some());
}

#[test]
fn parses_every_example_file() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut checked = 0_usize;
    let mut failures = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    let mut pending = paths;
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            if let Ok(children) = std::fs::read_dir(&path) {
                pending.extend(children.flatten().map(|entry| entry.path()));
            }
            continue;
        }
        if path.extension().and_then(std::ffi::OsStr::to_str) != Some("bplus") {
            continue;
        }
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        checked += 1;
        if let Err(error) = parse_program(&source, &path.to_string_lossy()) {
            failures.push(format!("{}: {:?}", path.display(), error.diagnostics()));
        }
    }
    assert!(checked > 0, "no example files found");
    assert!(failures.is_empty(), "parse failures: {failures:#?}");
}

#[test]
fn parses_layout_attributes_on_structs_and_fields() {
    let source = "#[repr(C)]\n#[align(16)]\nstruct Packet {\n #[align(4)]\n tag: u16,\n magic: be_u32,\n}\n#[packed]\nstruct Dense { x: u8 }\nfn main() {}\n";
    let program = parse_ok(source);
    let ItemKind::Struct(packet) = &program.items()[0].kind else {
        panic!("expected struct");
    };
    assert_eq!(packet.attributes.len(), 2);
    assert_eq!(packet.attributes[0].name, "repr");
    assert_eq!(packet.attributes[0].arg.as_deref(), Some("C"));
    assert_eq!(packet.attributes[1].name, "align");
    assert_eq!(packet.attributes[1].arg.as_deref(), Some("16"));
    assert_eq!(packet.fields.len(), 2);
    assert_eq!(packet.fields[0].attributes.len(), 1);
    assert_eq!(packet.fields[0].attributes[0].name, "align");
    assert_eq!(packet.fields[0].attributes[0].arg.as_deref(), Some("4"));
    assert_eq!(packet.fields[1].attributes.len(), 0);
    let ItemKind::Struct(dense) = &program.items()[1].kind else {
        panic!("expected struct");
    };
    assert_eq!(dense.attributes.len(), 1);
    assert_eq!(dense.attributes[0].name, "packed");
    assert_eq!(dense.attributes[0].arg, None);
}

#[test]
fn rejects_attributes_on_non_struct_items() {
    let error = parse_program("#[repr(C)]\nstate S {}", "test.bplus").expect_err("must fail");
    assert_eq!(error.diagnostics()[0].id(), "E0001");
}

#[test]
fn parses_inline_trait_bounds_and_self_type() {
    let program = parse_ok(
        "pure trait Score { fn score(x: Self) -> i64; } \
         fn combine<T: Score + Extra, U: Scale>(x: T, y: U) -> i64 { return 0 }",
    );
    let ItemKind::Trait(item_trait) = &program.items()[0].kind else {
        panic!("expected trait");
    };
    assert_eq!(item_trait.methods[0].params[0].ty.render(), "Self");
    let ItemKind::Function(function) = &program.items()[1].kind else {
        panic!("expected function");
    };
    assert_eq!(function.type_params, vec!["T".to_owned(), "U".to_owned()]);
    let bounds: Vec<(&str, &str)> = function
        .bounds
        .iter()
        .map(|bound| (bound.ty.as_str(), bound.trait_name.as_str()))
        .collect();
    assert_eq!(bounds, vec![("T", "Score"), ("T", "Extra"), ("U", "Scale")]);
}

#[test]
fn rejects_empty_trait_bound() {
    let error =
        parse_program("fn apply<T: >(x: T) -> T { return x }", "bad.bplus").expect_err("must fail");
    assert_eq!(error.diagnostics()[0].id(), "E0001");
}

#[test]
fn parses_const_generic_params_and_symbolic_array_length() {
    let program = parse_ok(
        "struct Buf<const N: i64> { data: [N]i64 } \
         fn at<T, const K: u64>(x: T) -> i64 { return K }",
    );
    let ItemKind::Struct(item_struct) = &program.items()[0].kind else {
        panic!("expected struct");
    };
    assert_eq!(item_struct.type_params, vec!["N".to_owned()]);
    assert_eq!(item_struct.const_params, vec!["N".to_owned()]);
    assert_eq!(item_struct.fields[0].ty.render(), "[N]i64");
    let ItemKind::Function(function) = &program.items()[1].kind else {
        panic!("expected function");
    };
    assert_eq!(function.type_params, vec!["T".to_owned(), "K".to_owned()]);
    assert_eq!(function.const_params, vec!["K".to_owned()]);
}

#[test]
fn rejects_excessive_nesting_with_diagnostic() {
    let cases = [
        format!("fn main() {{ {}1{} }}", "(".repeat(500), ")".repeat(500)),
        format!("fn main() {{ {}true {{ 1; }} }}", "if true { ".repeat(500)),
        format!("fn main() {{ {}1; }}", "while true { ".repeat(500)),
        format!("fn f(x: {}i64) {{}}", "*".repeat(500)),
        format!("fn main() {{ let x = {}; }}", "!".repeat(500)),
        format!(
            "fn main() {{ match 1 {{ {}1{} => 1 }} }}",
            "Option::Some(".repeat(500),
            ")".repeat(500)
        ),
    ];
    for source in cases {
        let error = parse_program(&source, "deep.bplus").expect_err("must fail cleanly");
        assert!(
            error.diagnostics().iter().any(|d| d.id() == "E0002"),
            "expected E0002, got {:?}",
            error.diagnostics()
        );
    }
}

#[test]
fn rejects_non_integer_const_parameter_type() {
    let error = parse_program("struct Buf<const N: bool> { data: [N]i64 }", "bad.bplus")
        .expect_err("must fail");
    assert_eq!(error.diagnostics()[0].id(), "E0001");
}

#[test]
fn parses_timeout_state_transitions() {
    let source = "state Wait { timeout(250) -> Done timeout(500) [ready] -> Self { print_i64(1) } } final state Done { }";
    let program = parse_program(source, "timeout.bplus").expect("parse");
    let ItemKind::State(state) = &program.items()[0].kind else {
        panic!("expected state");
    };
    let StateMember::Transition(first) = &state.members[0] else {
        panic!("expected transition");
    };
    assert_eq!(first.event, "timeout");
    assert!(first.timeout.is_some());
    assert!(first.guard.is_none());
    let StateMember::Transition(second) = &state.members[1] else {
        panic!("expected transition");
    };
    assert!(second.timeout.is_some());
    assert!(second.guard.is_some());
    assert!(second.body.is_some());
}

#[test]
fn parses_array_repeat_and_empty_array() {
    let program = parse_ok(
        "fn main() { var xs: [4]i64 = [7; 4]; let ys: [0]i64 = []; print_i64(xs[0] + ys[0]) }",
    );
    let ItemKind::Function(main) = &program.items()[0].kind else {
        panic!("expected function");
    };
    let StmtKind::Let(first) = &main.body.statements[0].kind else {
        panic!("expected let");
    };
    let init = first.init.as_ref().expect("initializer");
    let ExprKind::ArrayRepeat { element, count } = &init.kind else {
        panic!("expected array repeat");
    };
    assert_eq!(*count, 4);
    assert!(matches!(element.kind, ExprKind::Literal(_)));
    let StmtKind::Let(second) = &main.body.statements[1].kind else {
        panic!("expected let");
    };
    let init = second.init.as_ref().expect("initializer");
    assert!(matches!(&init.kind, ExprKind::Array(elements) if elements.is_empty()));
}
