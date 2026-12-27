use crate::{CheckedProgram, check_program};
use bpc_parser::ast::Program;
use bpc_parser::parse_program;
use bpc_resolver::{Resolution, resolve_program};

fn parse(source: &str) -> Program {
    match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    }
}

fn resolve(program: &Program) -> Resolution {
    match resolve_program(program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    }
}

fn check(source: &str) -> CheckedProgram {
    let program = parse(source);
    let resolution = resolve(&program);
    match check_program(&program, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("check failed: {:?}", error.diagnostics()),
    }
}

fn check_error_codes(source: &str) -> Vec<String> {
    let program = parse(source);
    let resolution = match resolve_program(&program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => {
            return error
                .diagnostics()
                .iter()
                .map(|diagnostic| diagnostic.id().to_owned())
                .collect();
        }
    };
    match check_program(&program, &resolution, "test.bplus") {
        Ok(_) => panic!("expected type checking to fail"),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.id().to_owned())
            .collect(),
    }
}

#[test]
fn rejects_constant_out_of_bounds_indices() {
    assert_eq!(
        check_error_codes("fn main() { let xs = [1, 2]; let y = xs[2]; }"),
        vec!["E0328".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let xs: [3]i64 = [1, 2, 3]; let y = xs[-1]; }"),
        vec!["E0328".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let xs = [1, 2, 3]; let y = xs[1 + 2]; }"),
        vec!["E0328".to_owned()]
    );
    check("fn main() { let xs = [1, 2, 3]; let y = xs[2]; print_i64(y); }");
}

#[test]
fn rejects_constant_division_by_zero() {
    assert_eq!(
        check_error_codes("fn main() { let x = 10 / 0; }"),
        vec!["E0329".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = 10 % (2 - 2); }"),
        vec!["E0329".to_owned()]
    );
    check("fn main() { let x = 10 / 2; print_i64(x); }");
}

#[test]
fn rejects_constant_overflow_and_bad_shifts() {
    assert_eq!(
        check_error_codes("fn main() { let x: i8 = 100 + 100; }"),
        vec!["E0331".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x: u8 = 200 + 100; }"),
        vec!["E0331".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x: i64 = 9223372036854775807 + 1; }"),
        vec!["E0331".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x: i8 = -(100 + 100); }"),
        vec!["E0331".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = 1 << 64; }"),
        vec!["E0332".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x: i8 = 1 << 8; }"),
        vec!["E0332".to_owned()]
    );
    check(
        "fn main() { let x: i64 = -9223372036854775808; let y: i8 = (100 + 20); let z = 1 << 62; print_i64(x); print_i64(y as i64); print_i64(z); }",
    );
}

#[test]
fn rejects_wrong_builtin_argument_types() {
    assert_eq!(
        check_error_codes("fn main() { let x = strlen(1); }"),
        vec!["E0306".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { print_bool(1); }"),
        vec!["E0306".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = min_i64(1, \"x\"); }"),
        vec!["E0306".to_owned()]
    );
    check(
        "fn main() { let a = strlen(\"ok\"); let b = strcmp(\"a\", \"b\"); let c = abs_i64(-1); let d = min_i64(1, 2); let e = max_i64(1, 2); print_bool(a > 0); print_i64(b + c + d + e); }",
    );
    assert_eq!(
        check_error_codes("fn main() { let x = file_open(1, 0); }"),
        vec!["E0306".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = write_file(\"a\", 1); }"),
        vec!["E0306".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = file_exists(1); }"),
        vec!["E0306".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = file_list(1); }"),
        vec!["E0306".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = file_make_dir(1); }"),
        vec!["E0306".to_owned()]
    );
    check(
        "fn main() { let entries: string = file_list(\"a\"); let made: i64 = file_make_dir(\"a\"); print(entries); print_i64(made); }",
    );
    check(
        "fn main() { let ok: bool = file_exists(\"a\"); let n: i64 = file_size(\"a\"); let t: string = read_file(\"a\"); let fd: i64 = file_open(\"a\", 0); let w: i64 = write_file(\"a\", t); let a: i64 = append_file(\"a\", t); let r: i64 = file_close(fd); let d: i64 = file_remove(\"a\"); print_bool(ok); print_i64(n + w + a + r + d); }",
    );
    assert_eq!(
        check_error_codes("fn main() { let x = mem_alloc(\"a\"); }"),
        vec!["E0306".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = mem_copy(1, 2, \"a\"); }"),
        vec!["E0306".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = str_concat(\"a\", 1); }"),
        vec!["E0306".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn main() { let x = i64_to_string(\"a\"); }"),
        vec!["E0306".to_owned()]
    );
    check(
        "fn main() { let p: i64 = mem_alloc(16); let f: i64 = mem_free(p); let c: i64 = mem_copy(p, p, 8); let v: i64 = mem_set(p, 1, 8); let a: i64 = mem_read_u8(p, 0); let b: i64 = mem_write_u8(p, 0, 1); let d: i64 = mem_read_i64(p, 0); let e: i64 = mem_write_i64(p, 0, 1); let s: string = str_concat(\"a\", \"b\"); let t: string = i64_to_string(a); print_i64(f + c + v + a + b + d + e); print(s); print(t); }",
    );
}

#[test]
fn rejects_duplicate_and_unknown_struct_fields() {
    assert_eq!(
        check_error_codes("struct P { x: i64 } fn main() { let p = P { x: 1, x: 2 }; }"),
        vec!["E0102".to_owned()]
    );
    assert_eq!(
        check_error_codes("struct P { x: i64 } fn main() { let p = P { x: 1, y: 2 }; }"),
        vec!["E0202".to_owned()]
    );
}

#[test]
fn auto_dereferences_reference_fields_and_indices() {
    check(
        "struct Inner { a: i32, b: u16 }\nstruct Outer { inner: Inner, data: [3]i32 }\nfn read(o: &Outer) -> i64 { return (o.inner.a as i64) + (o.data[2] as i64) }\nfn main() { var o = Outer { inner: Inner { a: 1, b: 2 }, data: [3, 4, 5] }; print_i64(read(&o)); }",
    );
    check(
        "struct Inner { a: i32 }\nfn bump(p: &mut Inner) { p.a = 4 }\nfn main() { var v = Inner { a: 1 }; bump(&mut v); print_i64(v.a as i64); }",
    );
    check(
        "struct Inner { a: i32 }\nfn main() { var arr: [2]Inner = [Inner { a: 1 }, Inner { a: 2 }]; var r: &mut [2]Inner = &mut arr; r[1].a = 7; print_i64(arr[1].a as i64); }",
    );
}

#[test]
fn rejects_writes_through_immutable_references() {
    assert_eq!(
        check_error_codes("struct Inner { a: i32 } fn bad(p: &Inner) { p.a = 4; } fn main() {}"),
        vec!["E0315".to_owned()]
    );
    assert_eq!(
        check_error_codes(
            "struct Inner { a: i32 } fn main() { var arr: [1]Inner = [Inner { a: 1 }]; let r: &[1]Inner = &arr; r[0].a = 2; }"
        ),
        vec!["E0315".to_owned()]
    );
}
