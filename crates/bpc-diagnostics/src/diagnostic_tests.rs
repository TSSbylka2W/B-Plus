use crate::{ByteSpan, Diagnostic, Severity, Stage};

#[test]
fn validates_regular_and_internal_diagnostics() {
    let span = ByteSpan::try_new(0, 3).expect("valid span");
    let valid = Diagnostic::try_new("E0001", Severity::Error, Stage::Parser, "bad token")
        .expect("valid id")
        .with_span(span)
        .with_help("remove token");
    assert!(valid.validate().is_ok());
    let missing_span =
        Diagnostic::try_new("E0001", Severity::Error, Stage::Parser, "x").expect("valid id");
    assert!(missing_span.validate().is_err());
    let internal =
        Diagnostic::try_new("E9999", Severity::Error, Stage::Internal, "boom").expect("valid id");
    assert!(internal.validate().is_err());
    let fixed = internal.with_trace_id("trace-1");
    assert!(fixed.validate().is_ok());
    let with_fix = Diagnostic::try_new("E9999", Severity::Error, Stage::Internal, "boom")
        .expect("valid id")
        .with_help("ignored")
        .with_span(span);
    assert!(with_fix.validate().is_err());
}

#[test]
fn orders_by_file_span_id() {
    let span = ByteSpan::try_new(4, 8).expect("valid span");
    let first = Diagnostic::try_new("E0002", Severity::Warning, Stage::Lexer, "b")
        .expect("valid id")
        .with_file("a.bplus")
        .with_span(span);
    let second = Diagnostic::try_new("E0001", Severity::Warning, Stage::Lexer, "a")
        .expect("valid id")
        .with_file("a.bplus")
        .with_span(span);
    assert_eq!(
        first
            .cmp_deterministic(&second)
            .cmp(&std::cmp::Ordering::Greater),
        std::cmp::Ordering::Equal
    );
}
