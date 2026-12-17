use crate::{CheckedProgram, check_program};
use bpc_parser::ast::Program;
use bpc_parser::{load_program, parse_program};
use bpc_resolver::{Resolution, resolve_program};

fn parse(source: &str) -> Program {
    match parse_program(source, "test.b+") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    }
}

fn resolve(program: &Program) -> Resolution {
    match resolve_program(program, "test.b+") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    }
}

fn check(source: &str) -> CheckedProgram {
    let program = parse(source);
    let resolution = resolve(&program);
    match check_program(&program, &resolution, "test.b+") {
        Ok(checked) => checked,
        Err(error) => panic!("check failed: {:?}", error.diagnostics()),
    }
}

fn check_error_codes(source: &str) -> Vec<String> {
    let program = parse(source);
    let resolution = resolve(&program);
    match check_program(&program, &resolution, "test.b+") {
        Ok(_) => panic!("expected type checking to fail"),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.id().to_owned())
            .collect(),
    }
}

#[test]
fn checks_functions_inference_and_calls() {
    let source = "fn add(a: i64, b: i64) -> i64 { return a + b; } fn main() { var total = add(1, 2); print_i64(total); }";
    let checked = check(source);
    assert!(!checked.is_empty());
}

#[test]
fn checks_c_style_for_and_ranges() {
    let source = "fn main() { var total: i64 = 0 for i in 0..4 { total += i } for j = 0; j < 4; j += 1 { total += j } print_i64(total) }";
    check(source);
}

#[test]
fn reports_literal_and_assignment_mismatch() {
    assert_eq!(
        check_error_codes("fn main() { let x: i64 = \"hi\" }"),
        vec!["E0301".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { var x = 1; x = true; }"),
        vec!["E0301".to_owned()]
    );
}

#[test]
fn reports_invalid_binary_and_unary_operands() {
    assert_eq!(
        check_error_codes("fn main() { let x = 1 + true }"),
        vec!["E0302".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = -true }"),
        vec!["E0303".to_owned()]
    );
}

#[test]
fn reports_call_arity_argument_and_callee_errors() {
    assert_eq!(
        check_error_codes("fn f(a: i64) {} fn main() { f(); f(\"x\"); }"),
        vec!["E0305".to_owned(), "E0306".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = 1; x() }"),
        vec!["E0304".to_owned()]
    );
}

#[test]
fn reports_field_and_index_errors() {
    assert_eq!(
        check_error_codes("struct P { x: i64 } fn main() { let p = P { x: 1 }; print_i64(p.y); }"),
        vec!["E0310".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let xs = [1, 2]; let y = xs[true]; }"),
        vec!["E0309".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = 1; let y = x[0]; }"),
        vec!["E0308".to_owned()]
    );
}

#[test]
fn reports_float_operator_errors() {
    assert_eq!(
        check_error_codes("fn main() { let a: f64 = 1.5; let b = a % a; }"),
        vec!["E0302".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { var a: f64 = 1.5; a %= 2.0; }"),
        vec!["E0302".to_owned()]
    );
}

#[test]
fn reports_reference_errors() {
    assert_eq!(
        check_error_codes(
            "fn bump(p: &mut i64) { *p += 1; } fn main() { var x: i64 = 1; bump(&x); }"
        ),
        vec!["E0306".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn bump(p: &i64) { *p += 1; } fn main() { var x: i64 = 1; }"),
        vec!["E0315".to_owned()]
    );
}

#[test]
fn reports_return_and_control_errors() {
    assert_eq!(
        check_error_codes("fn f() -> i64 { return \"x\"; } fn main() {}"),
        vec!["E0307".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { break; }"),
        vec!["E0312".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = 1; x = 2; }"),
        vec!["E0315".to_owned()]
    );
}

#[test]
fn reports_condition_and_match_arm_errors() {
    assert_eq!(
        check_error_codes("fn main() { if 1 { print(\"x\") } }"),
        vec!["E0313".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = match 1 { 1 => { 2 } _ => { true } }; }"),
        vec!["E0314".to_owned()]
    );
}

#[test]
fn reports_array_length_and_element_mismatch() {
    assert_eq!(
        check_error_codes("fn main() { let xs: [3]i64 = [1, 2]; }"),
        vec!["E0301".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let xs = [1, \"two\"]; }"),
        vec!["E0301".to_owned()]
    );
}

#[test]
fn checks_slices_and_len() {
    check(
        "fn sum(xs: []i64) -> i64 { return len(xs) + xs[0] }\nfn main() {\n var a: [2]i64 = [1, 2]\n print_i64(sum(a))\n print_i64(len(a))\n}",
    );
    assert_eq!(
        check_error_codes("fn main() { let x = 1; print_i64(len(x)); }"),
        vec!["E0306".to_owned()]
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
        if path.extension().and_then(std::ffi::OsStr::to_str) != Some("b+") {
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
        if let Err(error) = check_program(&parsed, &resolution, &file) {
            failures.push(format!(
                "{} check: {:?}",
                path.display(),
                error.diagnostics()
            ));
        }
    }
    assert!(checked > 0, "no example files found");
    assert!(failures.is_empty(), "type check failures: {failures:#?}");
}

#[test]
fn checks_structs_across_imported_files() {
    let dir = std::env::temp_dir().join(format!("bpc-typecheck-imports-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    std::fs::write(
        dir.join("model.b+"),
        "struct Row { name: i64, count: i64 }\nvar TOTAL: i64 = 0\nfn make_row(n: i64) -> Row { TOTAL = n; return Row { name: n, count: TOTAL + 1 }; }\n",
    )
    .expect("write model");
    let root_source = "import \"model.b+\"\nfn main() { let row: Row = make_row(4); print_i64(row.name + row.count); }\n";
    let root_path = dir.join("main.b+");
    let file = root_path.to_string_lossy().into_owned();
    let program = load_program(root_source, &file).expect("load multi-file program");
    let resolution = resolve_program(&program, &file).expect("resolve multi-file program");
    check_program(&program, &resolution, &file).expect("type check multi-file program");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reports_borrow_and_lifetime_errors() {
    let returned = check_error_codes("fn f() -> &i64 { var x: i64 = 1; return &x } fn main() {}");
    assert!(returned.iter().any(|code| code == "E0334"));
    let conflict = check_error_codes(
        "fn take(a: &mut i64, b: &mut i64) {} fn main() { var x: i64 = 1; take(&mut x, &mut x); }",
    );
    assert!(conflict.iter().any(|code| code == "E0333"));
    let shared =
        check_error_codes("fn main() { var x: i64 = 1; let r: &i64 = &x; x = 2; print_i64(*r); }");
    assert!(shared.iter().any(|code| code == "E0333"));
    let dangling = check_error_codes(
        "var G: i64 = 1; fn main() { let mut r: &i64 = &G; if true { var inner: i64 = 2; r = &inner; } }",
    );
    assert!(dangling.iter().any(|code| code == "E0334"));
    check(
        "fn bump(p: &mut i64) { *p += 1; } fn main() { var x: i64 = 1; bump(&mut x); bump(&mut x); let r: &i64 = &x; print_i64(*r); }",
    );
    check(
        "fn main() { var arr: [2]i64 = [1, 2]; let r: &mut [2]i64 = &mut arr; r[0] = 9; print_i64(arr[0]); }",
    );
}

#[test]
fn allows_disjoint_field_and_element_borrows() {
    check(
        "struct Pair { left: i64 right: i64 } fn swap(a: &mut i64, b: &mut i64) { *a += 1; *b += 2; } fn main() { var pair: Pair = Pair { left: 1, right: 2 }; swap(&mut pair.left, &mut pair.right); print_i64(pair.left + pair.right); }",
    );
    check(
        "fn bump(a: &mut i64, b: &mut i64) { *a += 1; *b += 2; } fn main() { var xs: [2]i64 = [1, 2]; bump(&mut xs[0], &mut xs[1]); print_i64(xs[0] + xs[1]); }",
    );
    let same_field = check_error_codes(
        "struct Pair { left: i64 right: i64 } fn bump(a: &mut i64, b: &mut i64) { *a += 1; *b += 2; } fn main() { var pair: Pair = Pair { left: 1, right: 2 }; bump(&mut pair.left, &mut pair.left); }",
    );
    assert!(same_field.iter().any(|code| code == "E0333"));
    let overlapping = check_error_codes(
        "struct Pair { left: i64 right: i64 } fn bump(a: &mut Pair, b: &mut i64) { *b += 1; a.left = 2; } fn main() { var pair: Pair = Pair { left: 1, right: 2 }; bump(&mut pair, &mut pair.left); }",
    );
    assert!(overlapping.iter().any(|code| code == "E0333"));
    let same_element = check_error_codes(
        "fn bump(a: &mut i64, b: &mut i64) { *a += 1; *b += 2; } fn main() { var xs: [2]i64 = [1, 2]; bump(&mut xs[1], &mut xs[1]); }",
    );
    assert!(same_element.iter().any(|code| code == "E0333"));
}
