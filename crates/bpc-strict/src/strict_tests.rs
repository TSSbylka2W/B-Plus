use crate::check_strict;
use bpc_parser::ast::Program;
use bpc_parser::{load_program, parse_program};
use bpc_resolver::{Resolution, resolve_program};
use bpc_typecheck::{CheckedProgram, check_program};

struct Frontend {
    program: Program,
    resolution: Resolution,
    checked: CheckedProgram,
    file: String,
}

fn frontend(source: &str) -> Frontend {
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
        Err(error) => panic!("type check failed: {:?}", error.diagnostics()),
    };
    Frontend {
        program,
        resolution,
        checked,
        file: "test.bplus".to_owned(),
    }
}

fn check_source(source: &str) {
    let front = frontend(source);
    if let Err(error) = check_strict(
        &front.program,
        &front.resolution,
        &front.checked,
        &front.file,
    ) {
        panic!("strict check failed: {:?}", error.diagnostics());
    }
}

fn strict_error_codes(source: &str) -> Vec<String> {
    let front = frontend(source);
    match check_strict(
        &front.program,
        &front.resolution,
        &front.checked,
        &front.file,
    ) {
        Ok(()) => panic!("expected strict checking to fail"),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.id().to_owned())
            .collect(),
    }
}

#[test]
fn accepts_exhaustive_enum_and_bool_matches() {
    check_source(
        "enum Color { Red, Green } fn f(c: Color) -> i64 { match c { Color.Red => { return 1 } Color.Green => { return 2 } } }",
    );
    check_source("fn f(b: bool) -> i64 { match b { true => { return 1 } false => { return 2 } } }");
    check_source("fn main() { let x: i8 = -128; let y: u8 = 255; print_i64(0) }");
}

#[test]
fn reports_non_exhaustive_matches() {
    assert_eq!(
        strict_error_codes(
            "enum Color { Red, Green, Blue } fn f(c: Color) -> i64 { match c { Color.Red => { return 1 } Color.Green => { return 2 } } }"
        ),
        vec!["E0401".to_owned(), "E0510".to_owned()]
    );
    assert_eq!(
        strict_error_codes("fn f(x: i64) -> i64 { match x { 1 => { return 1 } } }"),
        vec!["E0401".to_owned(), "E0510".to_owned()]
    );
}

#[test]
fn reports_unreachable_and_duplicate_match_arms() {
    assert_eq!(
        strict_error_codes("fn main() { match 1 { _ => { print(\"a\") } 1 => { print(\"b\") } } }"),
        vec!["E0402".to_owned()]
    );
    assert_eq!(
        strict_error_codes(
            "fn main() { match 1 { 1 => { print(\"a\") } 1 => { print(\"b\") } _ => { print(\"c\") } } }"
        ),
        vec!["E0403".to_owned()]
    );
}

#[test]
fn reports_missing_return_and_unreachable_statement() {
    assert_eq!(
        strict_error_codes("fn f() -> i64 { let x = 1; }"),
        vec!["E0406".to_owned()]
    );
    assert_eq!(
        strict_error_codes("fn f() -> i64 { return 1; let x = 2; }"),
        vec!["E0405".to_owned()]
    );
}

#[test]
fn reports_out_of_range_integer_literals() {
    assert_eq!(
        strict_error_codes("fn main() { let x: u8 = 300; }"),
        vec!["E0404".to_owned()]
    );
    assert_eq!(
        strict_error_codes("fn main() { let x: i8 = -129; }"),
        vec!["E0404".to_owned()]
    );
}

#[test]
fn checks_every_example_file() {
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
        let file = path.to_string_lossy();
        let parsed = match load_program(&source, &file) {
            Ok(program) => program,
            Err(diagnostics) => {
                failures.push(format!("{} parse: {diagnostics:?}", path.display()));
                continue;
            }
        };
        let resolution = match resolve_program(&parsed, &file) {
            Ok(resolution) => resolution,
            Err(error) => {
                failures.push(format!(
                    "{} resolve: {:?}",
                    path.display(),
                    error.diagnostics()
                ));
                continue;
            }
        };
        let typed = match check_program(&parsed, &resolution, &file) {
            Ok(typed) => typed,
            Err(error) => {
                failures.push(format!(
                    "{} typecheck: {:?}",
                    path.display(),
                    error.diagnostics()
                ));
                continue;
            }
        };
        let result = check_strict(&parsed, &resolution, &typed, &file);
        let stem = path.file_stem().and_then(std::ffi::OsStr::to_str);
        if stem == Some("bounds_fail") {
            let rejected = result.as_ref().err().is_some_and(|error| {
                error
                    .diagnostics()
                    .iter()
                    .any(|diagnostic| diagnostic.id() == "E0411")
            });
            if !rejected {
                failures.push(format!("{}: expected E0411", path.display()));
            }
            continue;
        }
        if let Err(error) = result {
            failures.push(format!(
                "{} strict: {:?}",
                path.display(),
                error.diagnostics()
            ));
        }
    }
    assert!(checked > 0, "no example files found");
    assert!(failures.is_empty(), "strict failures: {failures:#?}");
}
