use crate::tree::{entry_from_source, format_tree_entry, parse_tree_entry, tree_nodes};
use std::fs;

#[test]
fn tree_indexes_rust_and_std_signatures() {
    let root = std::env::temp_dir().join(format!("bpc-tree-test-{}", std::process::id()));
    let crate_dir = root.join("crates").join("demo").join("src");
    let std_dir = root.join("std");
    let _ = fs::create_dir_all(&crate_dir);
    let _ = fs::create_dir_all(&std_dir);
    let _ = fs::write(
        crate_dir.join("lib.rs"),
        "use demo::x;\npub fn alpha(value: i64) -> i64 {\n    beta(value)\n}\n\nstruct Beta {\n    x: i64,\n    y: i64,\n}\n\nenum Op {\n    Neg,\n    Not,\n}\n",
    );
    let _ = fs::write(
        std_dir.join("util.bplus"),
        "pure fn helper(a: i64) -> i64 {\n    alpha(a)\n}\n",
    );
    let nodes = tree_nodes(&root);
    assert!(nodes.iter().any(|node| {
        node.body.contains("crates/demo/src/lib.rs [lines=14]")
            && node.body.contains("imports: use demo::x;")
            && node.body.contains("struct Beta { x: i64, y: i64, }")
            && node.body.contains("enum Op { Neg, Not, }")
            && node.body.contains("alpha@2>beta@3")
            && node.body.contains("called_by: alpha@std/util.bplus:2")
    }));
    assert!(nodes.iter().any(|node| {
        node.body.contains("std/util.bplus [lines=3]") && node.body.contains("helper@1>alpha@2")
    }));
    let entry = entry_from_source("demo.rs", "fn a() {\n    b()\n}\n");
    let line = format_tree_entry(&entry);
    let parsed = parse_tree_entry(&line);
    assert!(parsed.is_some());
    if let Some(parsed) = parsed {
        assert_eq!(parsed.path, "demo.rs");
        assert!(parsed.calls.contains("a@1>b@2"));
    }
    let with_caller = parse_tree_entry(
        "crates/demo/src/lib.rs [lines=8] imports: - sigs: L2..4 pub fn alpha(a: i64) -> i64 called_by: helper@std/util.bplus:2",
    );
    assert!(with_caller.is_some());
    if let Some(parsed) = with_caller {
        assert_eq!(parsed.calls, "");
        assert_eq!(parsed.called_by, "helper@std/util.bplus:2");
    }
    let _ = fs::remove_dir_all(&root);
}
