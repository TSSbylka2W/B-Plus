use crate::explain::{Format, lookup, parse_format, render};
use std::collections::BTreeSet;

#[test]
fn catalog_ids_are_unique_and_nonempty() {
    let entries = crate::explain_catalog::FRONTEND
        .iter()
        .chain(crate::explain_layout::LAYOUT)
        .chain(crate::explain_strict::STRICT)
        .chain(crate::explain_middle::MIDDLE);
    let mut seen = BTreeSet::new();
    for entry in entries {
        assert!(seen.insert(entry.id), "duplicate code {}", entry.id);
        assert_ne!(entry.title, "");
        assert_ne!(entry.stage, "");
        assert_ne!(entry.message, "");
        assert_ne!(entry.help, "");
        assert_ne!(entry.example, "");
    }
    assert!(seen.len() >= 30);
}

#[test]
fn lookup_accepts_prefixed_and_bare_codes() {
    let prefixed = lookup("E0301").expect("known code");
    let lower = lookup("e0301").expect("known lower-case code");
    let bare = lookup("301").expect("bare numeric code");
    assert_eq!(prefixed.id, "E0301");
    assert_eq!(lower.id, prefixed.id);
    assert_eq!(bare.id, prefixed.id);
    assert_eq!(
        lookup("E0104").expect("import code").title,
        "unresolved import"
    );
    assert_eq!(
        lookup("E0702").expect("mir code").title,
        "out-of-range MIR id"
    );
    assert_eq!(
        lookup("E0324").expect("layout code").title,
        "implicit endian conversion"
    );
    assert_eq!(
        lookup("E0327").expect("gpu layout code").title,
        "invalid GPU layout"
    );
}

#[test]
fn lookup_rejects_bad_or_unknown_codes() {
    assert!(lookup("").is_err());
    assert!(lookup("E").is_err());
    assert!(lookup("EX01").is_err());
    assert!(lookup("E9999").expect_err("unknown").contains("E9999"));
}

#[test]
fn renders_human_and_json_views() {
    let entry = lookup("E0302").expect("known code");
    let human = render(entry, Format::Human);
    assert!(human.starts_with("E0302: invalid operands\n  stage:   type\n"));
    assert!(human.contains("  message: "));
    assert!(human.contains("  help:    "));
    assert!(human.contains("  example: "));
    let json = render(entry, Format::Json);
    assert!(json.starts_with("{\"schema\":\"bpc.explain/1\",\"id\":\"E0302\""));
    assert!(json.contains("\"stage\":\"type\""));
    assert!(json.contains("\"docs\":\"AGENTS/ERROR_CODES.md#E0302\""));
    assert!(json.ends_with("}\n"));
    let quoted = crate::explain::Entry {
        id: "E9999",
        title: "say \"hi\"",
        stage: "test",
        message: "a\nb\tc\\d",
        help: "x",
        example: "y",
    };
    let escaped = render(&quoted, Format::Json);
    assert!(escaped.contains("\\\"hi\\\""));
    assert!(escaped.contains("a\\nb\\tc\\\\d"));
}

#[test]
fn parses_format_names() {
    assert_eq!(parse_format("human"), Ok(Format::Human));
    assert_eq!(parse_format("json"), Ok(Format::Json));
    assert_eq!(parse_format("agent"), Ok(Format::Json));
    assert!(parse_format("xml").is_err());
}
