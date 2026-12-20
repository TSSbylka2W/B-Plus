use crate::{DefKind, Resolution, resolve_program};
use bpc_parser::ast::Program;
use bpc_parser::{load_program, parse_program};

fn parse(source: &str) -> Program {
    match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    }
}

fn resolve(source: &str) -> Resolution {
    let program = parse(source);
    match resolve_program(&program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    }
}

fn resolve_error_codes(source: &str) -> Vec<String> {
    let program = parse(source);
    match resolve_program(&program, "test.bplus") {
        Ok(_) => panic!("expected resolution to fail"),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.id().to_owned())
            .collect(),
    }
}

#[test]
fn resolves_functions_params_and_builtin_calls() {
    let source =
        "fn add(a: i64, b: i64) -> i64 { return a + b; } fn main() { print_i64(add(1, 2)); }";
    let resolution = resolve(source);
    for expected in ["a", "b", "add", "print_i64"] {
        assert!(
            resolution.references().iter().any(|r| r.name() == expected),
            "missing reference {expected}"
        );
    }
    assert!(
        resolution
            .defs_named("add")
            .any(|def| def.kind() == DefKind::Function)
    );
    let builtin = resolution
        .lookup_from_root("print_i64")
        .expect("builtin print_i64");
    assert_eq!(
        resolution.def(builtin).map(|def| def.kind()),
        Some(DefKind::BuiltinFunction)
    );
}

#[test]
fn reports_unknown_name_with_span_and_help() {
    let program = parse("fn main() { print_i64(missing) }");
    let error = resolve_program(&program, "test.bplus").expect_err("must fail");
    let diagnostic = error.diagnostics().first().expect("diagnostic");
    assert_eq!(diagnostic.id(), "E0101");
    assert!(diagnostic.message().contains("missing"));
    assert!(diagnostic.span().is_some());
    assert!(diagnostic.help().is_some());
}

#[test]
fn reports_duplicate_function_and_local() {
    assert_eq!(
        resolve_error_codes("fn f() {} fn f() {}"),
        vec!["E0107".to_owned()]
    );
    assert_eq!(
        resolve_error_codes("fn main() { let x = 1 let x = 2 }"),
        vec!["E0102".to_owned()]
    );
}

#[test]
fn resolves_struct_literals_and_checks_fields() {
    let source = "struct Point { x: i64, y: i64 } fn main() { let p = Point { x: 1, y: 2 }; print_i64(p.x) }";
    let resolution = resolve(source);
    let point = resolution.lookup_from_root("Point").expect("Point");
    let fields: Vec<&str> = resolution.fields_of(point).map(|def| def.name()).collect();
    assert_eq!(fields, vec!["x", "y"]);
    assert_eq!(
        resolve_error_codes("struct Point { x: i64 } fn main() { let p = Point { z: 1 }; }"),
        vec!["E0202".to_owned()]
    );
    assert_eq!(
        resolve_error_codes("struct Point { x: i64 } fn main() { let p = Point { x: 1, x: 2 }; }"),
        vec!["E0102".to_owned()]
    );
}

#[test]
fn resolves_state_machine_events_and_targets() {
    let source = "state Locked { var attempts = 0 entry { print(\"locked\") } on open [attempts < 2] -> Opened { attempts += 1 } always -> Self } state Opened { entry { print(\"opened\") } on close -> Locked } fire open fire close";
    let resolution = resolve(source);
    for expected in ["attempts", "open", "Opened", "close"] {
        assert!(
            resolution.references().iter().any(|r| r.name() == expected),
            "missing reference {expected}"
        );
    }
    assert!(
        resolution
            .defs_named("attempts")
            .any(|def| def.kind() == DefKind::StateVariable)
    );
    assert!(
        resolution
            .defs_named("open")
            .any(|def| def.kind() == DefKind::Event)
    );
    assert_eq!(
        resolve_error_codes("state A { on go -> Missing }"),
        vec!["E0101".to_owned()]
    );
    assert_eq!(
        resolve_error_codes(
            "state A { var n: i64 = 0 on go -> B } state B { on back [n > 0] -> A }"
        ),
        vec!["E0101".to_owned()]
    );
}

#[test]
fn resolves_pipeline_resources_passes_and_symbols() {
    let source = "pipeline Blur { resource scene { type = input format = \"rgba8\" } resource out { type = output format = \"rgba8\" } pass bright { shader = \"b.hlsl\" read = scene write = out dispatch(8, 8, 1) } }";
    let resolution = resolve(source);
    for expected in ["scene", "out", "input", "output", "dispatch"] {
        assert!(
            resolution.references().iter().any(|r| r.name() == expected),
            "missing reference {expected}"
        );
    }
    assert!(
        resolution
            .defs_named("scene")
            .any(|def| def.kind() == DefKind::PipelineResource)
    );
    assert!(
        resolution
            .defs_named("bright")
            .any(|def| def.kind() == DefKind::PipelinePass)
    );
    assert!(
        resolution
            .defs_named("input")
            .any(|def| def.kind() == DefKind::PipelineSymbol)
    );
}

#[test]
fn resolves_match_enum_paths() {
    let source = "enum Color { Red, Green } fn score(c: Color) -> i64 { match c { Color.Red => { return 10 } _ => { return 0 } } }";
    let resolution = resolve(source);
    let enum_def = resolution.lookup_from_root("Color").expect("Color");
    let variants: Vec<&str> = resolution
        .variants_of(enum_def)
        .map(|def| def.name())
        .collect();
    assert_eq!(variants, vec!["Red", "Green"]);
    let red = resolution
        .references()
        .iter()
        .find(|reference| reference.name() == "Red")
        .expect("Red reference");
    assert_eq!(
        resolution.def(red.target()).map(|def| def.kind()),
        Some(DefKind::EnumVariant)
    );
    assert_eq!(
        resolve_error_codes("enum Color { Red } fn main() { match 1 { Color.Blue => 1 } }"),
        vec!["E0101".to_owned()]
    );
}

#[test]
fn resolves_loops_and_rejects_out_of_scope_variable() {
    let source = "fn main() { var total: i64 = 0 for i in 0..4 { total += i } for j = 0; j < 4; j += 1 { let k = j total += k } print_i64(total) }";
    let resolution = resolve(source);
    for expected in ["i", "j", "k", "total"] {
        assert!(
            resolution.references().iter().any(|r| r.name() == expected),
            "missing reference {expected}"
        );
    }
    assert_eq!(
        resolve_error_codes("fn main() { for i in 0..4 { print_i64(i) } print_i64(i) }"),
        vec!["E0101".to_owned()]
    );
}

#[test]
fn reports_unknown_type_and_non_struct_literal() {
    assert_eq!(
        resolve_error_codes("fn f(x: Missing) {}"),
        vec!["E0101".to_owned()]
    );
    assert_eq!(
        resolve_error_codes("enum E { A } fn main() { let x = E { } }"),
        vec!["E0201".to_owned()]
    );
}

#[test]
fn resolves_every_example_file() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut pending: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    pending.sort();
    let mut checked = 0_usize;
    let mut failures = Vec::new();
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
        let parsed = match load_program(&source, &path.to_string_lossy()) {
            Ok(program) => program,
            Err(diagnostics) => {
                failures.push(format!("{} parse: {diagnostics:?}", path.display()));
                continue;
            }
        };
        if let Err(error) = resolve_program(&parsed, &path.to_string_lossy()) {
            failures.push(format!(
                "{} resolve: {:?}",
                path.display(),
                error.diagnostics()
            ));
        }
    }
    assert!(checked > 0, "no example files found");
    assert!(failures.is_empty(), "resolution failures: {failures:#?}");
}
