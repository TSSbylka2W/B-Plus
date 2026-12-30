use crate::fixer::fix_source;
use crate::pipeline;

fn assert_clean(source: &str) {
    assert!(
        pipeline::frontend(source, "test.bplus").is_ok(),
        "residual diagnostics in:\n{source}"
    );
}

#[test]
fn fixes_unreachable_statement() {
    let source = "fn compute_value() -> i64 {\n    return 1;\n    let x = 2;\n}\n";
    let (fixed, applied) = fix_source(source, "test.bplus");
    assert!(
        applied
            .iter()
            .any(|title| title == "remove unreachable statement")
    );
    assert!(!fixed.contains("let x"));
    assert_clean(&fixed);
}

#[test]
fn fixes_excessive_blank_lines() {
    let source = "fn main() {\n    print(\"ok\")\n\n\n\n}\n";
    let (fixed, applied) = fix_source(source, "test.bplus");
    assert!(
        applied
            .iter()
            .any(|title| title == "remove blank line before closing brace")
    );
    assert_eq!(fixed, "fn main() {\n    print(\"ok\")\n}\n");
    assert_clean(&fixed);
    let (again, titles) = fix_source(&fixed, "test.bplus");
    assert_eq!(again, fixed);
    assert_eq!(titles, Vec::<String>::new());
    let spaced = "fn main() {\n    print(\"a\")\n\n\n    print(\"b\")\n\n}\n";
    let (collapsed, collapsed_titles) = fix_source(spaced, "test.bplus");
    assert!(
        collapsed_titles
            .iter()
            .any(|title| title == "collapse consecutive blank lines")
    );
    assert_eq!(
        collapsed,
        "fn main() {\n    print(\"a\")\n\n    print(\"b\")\n}\n"
    );
    assert_clean(&collapsed);
}

#[test]
fn fixes_missing_closing_delimiters() {
    let source = "fn main() {\n    print(\"x\"\n";
    let (fixed, applied) = fix_source(source, "test.bplus");
    assert_eq!(applied.len(), 2);
    assert_clean(&fixed);
}

#[test]
fn fixes_duplicate_and_unreachable_match_arms() {
    let duplicate = "fn main() {\n    match 1 {\n        1 => { print(\"a\") }\n        1 => { print(\"b\") }\n        _ => { print(\"c\") }\n    }\n}\n";
    let (fixed, applied) = fix_source(duplicate, "test.bplus");
    assert!(
        applied
            .iter()
            .any(|title| title == "remove duplicate match arm")
    );
    assert!(!fixed.contains("print(\"b\")"));
    assert_clean(&fixed);

    let unreachable = "fn main() {\n    match 1 {\n        _ => { print(\"a\") }\n        1 => { print(\"b\") }\n    }\n}\n";
    let (fixed, applied) = fix_source(unreachable, "test.bplus");
    assert!(
        applied
            .iter()
            .any(|title| title == "remove unreachable match arm")
    );
    assert!(!fixed.contains("print(\"b\")"));
    assert_clean(&fixed);
}

#[test]
fn fixes_immutable_binding_of_let() {
    let source = "fn main() {\n    let x = 1\n    x = 2\n}\n";
    let (fixed, applied) = fix_source(source, "test.bplus");
    assert!(
        applied
            .iter()
            .any(|title| title == "make the binding mutable")
    );
    assert!(fixed.contains("let mut x = 1"));
    assert_clean(&fixed);
}

#[test]
fn does_not_rewrite_const_into_mutable_binding() {
    let source = "fn main() {\n    const x = 1\n    x = 2\n}\n";
    let (fixed, applied) = fix_source(source, "test.bplus");
    assert_eq!(fixed, source);
    assert!(applied.is_empty(), "unexpected fixes: {applied:?}");
}

#[test]
fn leaves_valid_source_unchanged() {
    let source = "fn main() {}\n";
    let (fixed, applied) = fix_source(source, "test.bplus");
    assert_eq!(fixed, source);
    assert!(applied.is_empty(), "unexpected fixes: {applied:?}");
}
