use crate::ast::{ExprKind, ItemKind, StmtKind};
use crate::parse_program;

fn parse_ok(source: &str) -> crate::ast::Program {
    match parse_program(source, "test.b+") {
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
    let program = parse_ok("import \"lib/math.b+\";\nimport \"other.b+\"\nfn main() {}");
    assert_eq!(program.items().len(), 3);
    match &program.items()[0].kind {
        ItemKind::Import(import) => assert_eq!(import.path, "lib/math.b+"),
        other => panic!("unexpected item: {other:?}"),
    }
    match &program.items()[1].kind {
        ItemKind::Import(import) => assert_eq!(import.path, "other.b+"),
        other => panic!("unexpected item: {other:?}"),
    }
    let error =
        parse_program("import missing\nfn main() {}", "test.b+").expect_err("path must be quoted");
    assert_eq!(error.diagnostics()[0].id(), "E0001");
}

#[test]
fn reports_diagnostic_with_help() {
    let error = parse_program("fn main( { }", "bad.b+").expect_err("must fail");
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
        if path.extension().and_then(std::ffi::OsStr::to_str) != Some("b+") {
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
    let error = parse_program("#[repr(C)]\nfn main() {}", "test.b+").expect_err("must fail");
    assert_eq!(error.diagnostics()[0].id(), "E0001");
}
