use bpc_vault::{
    Vault, context, default_context_limit, file_briefing, file_briefing_mode, load_index,
    parse_tree_entry, sync_workspace, tree_nodes,
};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("bpc-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join("crates").join("demo").join("src"));
    let _ = fs::create_dir_all(root.join("std"));
    root
}

fn tree_vault(root: &Path) -> Vault {
    let mut vault = Vault::new();
    for node in tree_nodes(root) {
        let _ = vault.insert(node);
    }
    vault
}

#[test]
fn context_returns_numbered_bodies_and_full_type_definitions() {
    let root = temp_root("body-context");
    let lib = root.join("crates").join("demo").join("src").join("lib.rs");
    let source = "pub struct Pair {\n    pub left: i64,\n    pub right: i64,\n}\n\npub fn short(a: i64) -> i64 {\n    let x = a + 1;\n\n    return x\n}\n";
    assert!(fs::write(&lib, source).is_ok());
    let vault = tree_vault(&root);
    let limit = default_context_limit();
    let short = context(&vault, "short", limit);
    assert!(short.contains("code:"), "{short}");
    assert!(
        short.contains("L6: pub fn short(a: i64) -> i64 {"),
        "{short}"
    );
    assert!(short.contains("L7:     let x = a + 1;"), "{short}");
    assert!(short.contains("L9:     return x"), "{short}");
    assert!(!short.contains("L8:"), "{short}");
    let pair = context(&vault, "Pair", limit);
    assert!(pair.contains("L1: pub struct Pair {"), "{pair}");
    assert!(pair.contains("L2:     pub left: i64,"), "{pair}");
    assert!(pair.contains("L3:     pub right: i64,"), "{pair}");
    assert!(pair.contains("L4: }"), "{pair}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn long_function_is_omitted_and_file_range_is_capped_at_forty_lines() {
    let root = temp_root("body-long");
    let lib = root.join("crates").join("demo").join("src").join("lib.rs");
    let mut source = String::from("pub fn long(a: i64) -> i64 {\n");
    for index in 0..44 {
        let _ = writeln!(source, "    let v{index} = a + {index};");
    }
    source.push_str("    return v43\n}\n");
    assert!(fs::write(&lib, &source).is_ok());
    let vault = tree_vault(&root);
    let ctx = context(&vault, "long", default_context_limit());
    assert!(ctx.contains("long:"), "{ctx}");
    assert!(
        ctx.contains("mem7d_file(\"crates/demo/src/lib.rs\", lines=\"1..40\")"),
        "{ctx}"
    );
    assert!(!ctx.contains("let v0 = a + 0"), "{ctx}");
    let full = bpc_vault::context_in_root(&root, &vault, "long", default_context_limit());
    assert!(full.contains("L2:     let v0 = a + 0;"), "{full}");
    assert!(full.contains("return v43"), "{full}");
    assert!(full.contains("L47: }"), "{full}");
    let lined = bpc_vault::context_in_root(
        &root,
        &vault,
        "crates/demo/src/lib.rs:30",
        default_context_limit(),
    );
    assert!(lined.contains("at line 30"), "{lined}");
    assert!(lined.contains("L20:") && lined.contains("L30:"), "{lined}");
    let ranged = file_briefing(&root, "crates/demo/src/lib.rs", None, Some("1..47"));
    assert!(ranged.is_ok());
    if let Ok(body) = ranged {
        assert!(body.contains("lines 1..40:"), "{body}");
        assert!(body.contains("L1: pub fn long(a: i64) -> i64 {"), "{body}");
        assert!(body.contains("L40:"), "{body}");
        assert!(!body.contains("L41:"), "{body}");
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn sync_persists_tree_bodies_without_duplicating_them_in_source_nodes() {
    let root = temp_root("body-sync");
    let lib = root.join("crates").join("demo").join("src").join("lib.rs");
    let std_file = root.join("std").join("demo.bplus");
    assert!(
        fs::write(
            &lib,
            "pub fn short(a: i64) -> i64 {\n    let x = a + 1;\n    return x\n}\n",
        )
        .is_ok()
    );
    assert!(
        fs::write(
            &std_file,
            "pure fn helper(a: i64) -> i64 {\n    return a + 7\n}\n",
        )
        .is_ok()
    );
    assert!(sync_workspace(&root).is_ok());
    let loaded = load_index(&root);
    assert!(loaded.is_ok());
    if let Ok(vault) = loaded {
        let tree_entry = vault
            .nodes
            .iter()
            .filter(|node| node.id.starts_with("tree-project-"))
            .flat_map(|node| node.body.lines())
            .filter_map(parse_tree_entry)
            .find(|entry| entry.path == "crates/demo/src/lib.rs");
        assert!(tree_entry.is_some());
        if let Some(entry) = tree_entry {
            assert!(
                entry
                    .bodies
                    .iter()
                    .any(|body| body.contains("L2:     let x = a + 1;")),
                "{:?}",
                entry.bodies
            );
        }
        let source_node = vault
            .nodes
            .iter()
            .find(|node| node.id == "src-std-demo-bplus");
        assert!(source_node.is_some());
        if let Some(node) = source_node {
            assert!(!node.body.contains("return a + 7"), "{}", node.body);
        }
        let ctx = context(&vault, "helper", default_context_limit());
        assert!(ctx.contains("L2:     return a + 7"), "{ctx}");
        let short = context(&vault, "short", default_context_limit());
        assert!(short.contains("L2:     let x = a + 1;"), "{short}");
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn file_briefing_outline_continue_hint_and_related_tests() {
    let root = std::env::temp_dir().join(format!("bpc-file-mode-test-{}", std::process::id()));
    let src = root.join("crates").join("demo").join("src");
    let tests = root.join("crates").join("demo").join("tests");
    let _ = fs::create_dir_all(&src);
    let _ = fs::create_dir_all(&tests);
    let mut source = String::from("pub fn build(a: i64) -> i64 {\n    a + 1\n}\n");
    for index in 0..320 {
        let _ = writeln!(source, "pub fn extra_{index}() -> i64 {{ {index} }}");
    }
    assert!(fs::write(src.join("lib.rs"), &source).is_ok());
    assert!(
        fs::write(
            tests.join("demo_tests.rs"),
            "#[test]\nfn build_works() {\n    let x = build(1);\n    assert!(x == 2);\n}\n",
        )
        .is_ok()
    );
    let outline = file_briefing_mode(
        &root,
        "crates/demo/src/lib.rs",
        None,
        None,
        Some("outline"),
    );
    assert!(outline.is_ok());
    if let Ok(text) = outline {
        assert!(text.contains("outline (321):"), "{text}");
        assert!(text.contains("L1..3 pub fn build"), "{text}");
        assert!(
            text.contains("crates/demo/tests/demo_tests.rs:2 fn build_works"),
            "{text}"
        );
        assert!(!text.contains("source L1"), "{text}");
    }
    let full = file_briefing_mode(&root, "crates/demo/src/lib.rs", None, None, None);
    assert!(full.is_ok());
    if let Ok(text) = full {
        assert!(
            text.contains("continue: mem7d_file(\"crates/demo/src/lib.rs\", lines=\"301..323\")"),
            "{text}"
        );
        assert!(text.contains("tests:"), "{text}");
    }
    let _ = fs::remove_dir_all(&root);
}
