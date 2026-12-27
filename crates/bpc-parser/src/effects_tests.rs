use crate::ast::ItemKind;
use crate::parse_program;

#[test]
fn parses_needs_effect_attribute() {
    let program = parse_program(
        "fn read() -> i64 needs { Fs, Net } { return 1 } fn main() { }",
        "effects.bplus",
    )
    .expect("parse needs clause");
    let function = program
        .items()
        .first()
        .and_then(|item| match &item.kind {
            ItemKind::Function(function) => Some(function),
            _ => None,
        })
        .expect("function item");
    let attribute = function
        .attributes
        .iter()
        .find(|attribute| attribute.name == "needs")
        .expect("needs attribute");
    assert_eq!(attribute.arg.as_deref(), Some("Fs,Net"));
}

#[test]
fn parses_single_needs_and_prefix_attributes() {
    let program = parse_program(
        "fn helper(x: i64) -> i64 needs Fs requires x >= 0 { return x } fn main() { }",
        "effects.bplus",
    )
    .expect("parse single needs");
    let function = program
        .items()
        .first()
        .and_then(|item| match &item.kind {
            ItemKind::Function(function) => Some(function),
            _ => None,
        })
        .expect("function item");
    assert!(
        function
            .attributes
            .iter()
            .any(|attribute| attribute.name == "needs" && attribute.arg.as_deref() == Some("Fs"))
    );
    assert_eq!(function.clauses.len(), 1);
    assert_eq!(
        function.clauses.first().map(|clause| clause.kind),
        Some(crate::ast::ContractKind::Requires)
    );
}

#[test]
fn parses_test_provide_effects() {
    let program = parse_program(
        "test \"reads\" provide { Fs, Net } { assert(true) } test \"plain\" { assert(true) } fn main() { }",
        "effects.bplus",
    )
    .expect("parse provide");
    let tests = program.tests();
    assert_eq!(tests.len(), 2);
    assert_eq!(
        tests.first().map(|test| test.provided.clone()),
        Some(vec!["Fs".to_owned(), "Net".to_owned()])
    );
    assert!(tests.get(1).is_some_and(|test| test.provided.is_empty()));
}

#[test]
fn rejects_unknown_and_empty_effects() {
    let unknown = parse_program("fn bad() needs Clock { } fn main() { }", "effects.bplus")
        .expect_err("unknown effect must fail");
    assert!(
        unknown
            .diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.id() == "E0001"
                && diagnostic.message().contains("unknown effect `Clock`"))
    );
    let empty = parse_program("fn bad() needs { } { } fn main() { }", "effects.bplus")
        .expect_err("empty needs list must fail");
    assert!(
        empty
            .diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.message().contains("at least one capability"))
    );
    let bad_test = parse_program(
        "test \"bad\" provide { Fs, 1 } { } fn main() { }",
        "effects.bplus",
    )
    .expect_err("bad provide list must fail");
    assert_ne!(bad_test.diagnostics().len(), 0);
}
