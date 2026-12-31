use crate::explain::{Format, lookup, parse_format, render};
use std::collections::BTreeSet;

const ACTIVE_CODES: &str = "E0001 E0002 E0101 E0102 E0104 E0107 E0201 E0202 E0301 E0302 E0303 E0304 E0305 E0306 E0307 E0308 E0309 E0310 E0311 E0312 E0313 E0314 E0315 E0317 E0320 E0321 E0322 E0323 E0324 E0325 E0326 E0327 E0328 E0329 E0330 E0331 E0332 E0333 E0334 E0335 E0401 E0402 E0403 E0404 E0405 E0406 E0411 E0412 E0413 E0414 E0415 E0416 E0417 E0418 E0419 E0420 E0421 E0422 E0423 E0424 E0425 E0426 E0427 E0428 E0429 E0430 E0431 E0432 E0433 E0434 E0435 E0436 E0437 E0438 E0439 E0440 E0441 E0442 E0443 E0444 E0445 E0446 E0447 E0448 E0449 E0450 E0451 E0452 E0453 E0454 E0455 E0456 E0457 E0458 E0459 E0460 E0461 E0462 E0463 E0464 E0465 E0466 E0467 E0468 E0469 E0470 E0501 E0502 E0503 E0504 E0510 E0511 E0512 E0513 E0514 E0515 E0520 E0521 E0522 E0523 E0524 E0525 E0526 E0527 E0528 E0529 E0530 E0531 E0532 E0533 E0534 E0535 E0536 E0537 E0538 E0539 E0540 E0541 E0542 E0543 E0544 E0545 E0546 E0547 E0548 E0549 E0550 E0551 E0552 E0553 E0554 E0555 E0556 E0557 E0558 E0559 E0560 E0561 E0562 E0563 E0564 E0565 E0566 E0567 E0568 E0569 E0570 E0571 E0572 E0573 E0574 E0575 E0576 E0577 E0578 E0579 E0580 E0581 E0582 E0583 E0584 E0601 E0602 E0603 E0604 E0701 E0702 E0703 E0704";

#[test]
fn catalog_ids_are_unique_and_nonempty() {
    let entries = crate::explain_catalog::FRONTEND
        .iter()
        .chain(crate::explain_layout::LAYOUT)
        .chain(crate::explain_strict::STRICT)
        .chain(crate::explain_strict_ext::STRICT_EXT)
        .chain(crate::explain::explain_hard_style::HARD_STYLE_A)
        .chain(crate::explain::explain_hard_style::HARD_STYLE_B)
        .chain(crate::explain::explain_hard_style_ext::HARD_STYLE_EXT)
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
    let expected: BTreeSet<&str> = ACTIVE_CODES.split_whitespace().collect();
    assert_eq!(
        seen, expected,
        "bpc explain catalog must match every emitted diagnostic code"
    );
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
    assert_eq!(parse_format("agent"), Ok(Format::Agent));
    assert!(parse_format("xml").is_err());
}

#[test]
fn agent_format_includes_canonical_fix_cards() {
    let checked = lookup("E0559").expect("E0559 card");
    let agent = render(checked, Format::Agent);
    assert!(agent.contains("canonical_fix"));
    assert!(agent.contains("imul"));
    assert!(agent.contains("OF"));
    assert!(agent.contains("-9223372036854775807 - 1"));
    let tail = render(lookup("E0560").expect("E0560 card"), Format::Agent);
    assert!(tail.contains("if index < length { return err }"));
    let invariant = render(lookup("E0561").expect("E0561 card"), Format::Agent);
    assert!(invariant.contains("let sign: i64 = if negative { -1 } else { 1 }"));
    assert!(invariant.contains("digit * sign"));
    let default_json = render(checked, Format::Json);
    assert!(!default_json.contains("canonical_fix"));
    let vault = bpc_vault::builtin_vault();
    assert!(
        vault
            .nodes
            .iter()
            .any(|node| node.tags.iter().any(|tag| tag == "canonical_fix"))
    );
}
