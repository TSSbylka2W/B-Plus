use bpc_vault::{BRIEFING_LIMIT, Node, Vault, briefing, file_briefing};
use std::fs;

#[test]
fn briefing_shows_two_newest_memory_facts_in_recent() {
    let mut vault = Vault::new();
    for (id, stamp, title, body) in [
        ("mem-old", 100_u64, "Old fact", "older body"),
        ("mem-mid", 200, "Middle fact", "middle body"),
        ("mem-new", 300, "Newest fact", "newest body"),
        ("other", 400, "Not memory", "ignored"),
    ] {
        let mut node = Node::new(id, 4, title, &["memory", "mem7d"], body);
        node.stamp = stamp;
        let _ = vault.insert(node);
    }
    let text = briefing(&vault, "unrelated task", BRIEFING_LIMIT);
    assert!(text.contains("RECENT:"), "{text}");
    assert!(text.contains("Newest fact: newest body"), "{text}");
    assert!(text.contains("Middle fact: middle body"), "{text}");
    assert!(!text.contains("Old fact: older body"), "{text}");
    assert!(!text.contains("Not memory: ignored"), "{text}");
    let newest_at = text.find("Newest fact").unwrap_or(0);
    let middle_at = text.find("Middle fact").unwrap_or(0);
    assert!(newest_at > 0 && newest_at < middle_at, "{text}");
    assert!(text.chars().count() <= BRIEFING_LIMIT);
}

#[test]
fn file_briefing_warns_about_line_and_function_invariants() {
    let root = std::env::temp_dir().join(format!("bpc-warn-view-{}", std::process::id()));
    let src = root.join("crates").join("demo").join("src");
    let _ = fs::create_dir_all(&src);
    let big = format!("// legacy note\n{}", "fn line() {}\n".repeat(302));
    let _ = fs::write(src.join("big.rs"), big);
    let mut long_fn = String::from("pub fn long() -> i64 {\n");
    for index in 0..105 {
        long_fn.push_str("    let _ = ");
        long_fn.push_str(&index.to_string());
        long_fn.push_str(";\n");
    }
    long_fn.push_str("    0\n}\n");
    let _ = fs::write(src.join("long.rs"), long_fn);
    let big_text = file_briefing(&root, "crates/demo/src/big.rs", None, None).unwrap_or_default();
    assert!(
        big_text.contains("WARN: crates/demo/src/big.rs 303/300 lines"),
        "{big_text}"
    );
    assert!(
        big_text.contains("1 comment line(s) (must be 0)"),
        "{big_text}"
    );
    let long_text = file_briefing(&root, "crates/demo/src/long.rs", None, None).unwrap_or_default();
    assert!(
        long_text.contains("WARN: fn long L1..108 108/100 lines"),
        "{long_text}"
    );
    let _ = fs::remove_dir_all(&root);
}
