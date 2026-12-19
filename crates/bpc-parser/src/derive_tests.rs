use crate::ast::ItemKind;
use crate::load_program;

fn expect_ok(source: &str) -> crate::ast::Program {
    match load_program(source, "derive_test.bplus") {
        Ok(program) => program,
        Err(errors) => panic!("load failed: {errors:?}"),
    }
}

fn expect_error(source: &str) -> String {
    let Err(errors) = load_program(source, "derive_test.bplus") else {
        panic!("expected a derive error");
    };
    let first = errors.first().expect("diagnostic");
    assert_eq!(first.id(), "E0001");
    first.message().to_owned()
}

#[test]
fn derives_generate_traits_helpers_and_impls() {
    let source = "#[derive(Clone, Eq, Debug)]\nstruct Point { x: i64, y: i64 }\n\nfn main() {\n    let p: Point = Point { x: 1, y: 2 }\n    print(Point.debug(Point.clone(p)))\n    print_bool(Point.eq(p, p))\n}\n";
    let program = expect_ok(source);
    let mut functions = Vec::new();
    for item in program.items() {
        if let ItemKind::Function(function) = &item.kind {
            functions.push(function.name.clone());
        }
    }
    assert!(
        functions
            .iter()
            .any(|name| name == "__bpc_derive_clone_Point")
    );
    assert!(functions.iter().any(|name| name == "__bpc_derive_eq_Point"));
    assert!(
        functions
            .iter()
            .any(|name| name == "__bpc_derive_debug_Point")
    );
    assert!(functions.iter().any(|name| name == "clone"));
    assert!(functions.iter().any(|name| name == "eq"));
    assert!(functions.iter().any(|name| name == "debug"));
}

#[test]
fn reuses_existing_builtin_traits_when_present() {
    let source =
        "trait Clone { fn clone(x: Self) -> Self; }\n#[derive(Clone)]\nstruct Point { x: i64 }\n";
    let program = expect_ok(source);
    let clone_functions = program
        .items()
        .iter()
        .filter(
            |item| matches!(&item.kind, ItemKind::Function(function) if function.name == "clone"),
        )
        .count();
    assert_eq!(clone_functions, 1);
}

#[test]
fn rejects_unknown_derive_name() {
    let message = expect_error("#[derive(Clone, Copy)]\nstruct Point { x: i64 }\n");
    assert!(message.contains("unsupported derive `Copy`"), "{message}");
}

#[test]
fn rejects_missing_trait_list() {
    let message = expect_error("#[derive]\nstruct Point { x: i64 }\n");
    assert!(message.contains("needs a trait list"), "{message}");
}

#[test]
fn rejects_derive_on_function() {
    let message = expect_error("#[derive(Clone)]\nfn helper() -> i64 { return 1 }\n");
    assert!(
        message.contains("only supported on structs and enums"),
        "{message}"
    );
}

#[test]
fn rejects_nested_type_without_matching_derive() {
    let message =
        expect_error("struct Inner { x: i64 }\n#[derive(Clone)]\nstruct Outer { inner: Inner }\n");
    assert!(message.contains("must also derive `Clone`"), "{message}");
}

#[test]
fn rejects_debug_for_float_field() {
    let message = expect_error("#[derive(Debug)]\nstruct Real { value: f64 }\n");
    assert!(message.contains("cannot derive `Debug`"), "{message}");
}

#[test]
fn allows_clone_and_eq_for_float_fields() {
    let source = "#[derive(Clone, Eq)]\nstruct Real { value: f64 }\n";
    let program = expect_ok(source);
    let impl_count = program
        .items()
        .iter()
        .filter(|item| matches!(&item.kind, ItemKind::Function(function) if function.attributes.iter().any(|attribute| attribute.name == "trait")))
        .count();
    assert_eq!(impl_count, 2);
}

#[test]
fn rejects_unsupported_field_type() {
    let message = expect_error("#[derive(Clone)]\nstruct Holder { raw: *i64 }\n");
    assert!(message.contains("unsupported field type"), "{message}");
}
