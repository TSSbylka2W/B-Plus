use bpc_vault::{
    BRIEFING_LIMIT, Node, Vault, briefing, build_vault, context, context_in_root, extract_imports,
    extract_signature_spans, extract_signatures,
};
use std::path::Path;

#[test]
fn briefing_combines_invariants_tree_template_and_postmortem() {
    let mut vault = Vault::new();
    let tree = "crates/bpc-vault/src/query.rs [lines=180] imports: use crate::model::Vault; sigs: L12..15 pub fn query(vault: &Vault, raw: &str, options: QueryOptions) -> Slice";
    for node in [
        Node::new(
            "tree-project-bpc-vault-1",
            7,
            "Project tree: bpc-vault #1",
            &["tree", "autosync"],
            tree,
        ),
        Node::new(
            "mem-post",
            3,
            "Postmortem: query budget",
            &["memory", "mem7d", "postmortem"],
            "Симптом -> Причина -> Как проверять: query budget truncated postmortem text unexpectedly.",
        ),
        Node::new(
            "canonical-fix-query",
            3,
            "Query template",
            &["canonical_fix", "contract"],
            "fn query_example() {\n    let slice = query(&vault, \"addr\", options)\n}",
        ),
    ] {
        let _ = vault.insert(node);
    }
    let text = briefing(&vault, "query postmortem budget", BRIEFING_LIMIT);
    for needle in [
        "file <= 300 lines",
        "function <= 100 lines",
        "addr == 0",
        "zero comments",
        "query.rs [lines=180]",
        "imports: use crate::model::Vault;",
        "L12..15 pub fn query",
        "Postmortem: query budget",
        "TEMPLATE:",
        "mem7d_file",
    ] {
        assert!(text.contains(needle), "missing {needle}");
    }
    assert!(text.chars().count() <= BRIEFING_LIMIT);
}

#[test]
fn context_prefers_symbol_definition_over_consumer_files() {
    let mut vault = Vault::new();
    let tree = "crates/a/src/pipeline.rs [lines=40] imports: use bpc_diag::Diagnostic; sigs: L1..5 pub fn with_source() -> Vec<Diagnostic> ;; L7..11 pub fn check() -> Vec<Diagnostic> ;; L13..17 pub fn run() -> Vec<Diagnostic> ;; L19..23 pub fn lower() -> Vec<Diagnostic>\ncrates/bpc-diag/src/diagnostic.rs [lines=30] imports: use crate::span::ByteSpan; sigs: L4..8 pub struct Diagnostic { id: String } ;; L10..14 pub fn try_new() -> Diagnostic";
    let _ = vault.insert(Node::new(
        "tree-project-1",
        4,
        "Project tree #1",
        &["tree", "autosync", "project"],
        tree,
    ));
    let text = context(&vault, "Diagnostic", 4800);
    assert!(
        text.contains("TARGET crates/bpc-diag/src/diagnostic.rs"),
        "{text}"
    );
    assert!(text.contains("pub struct Diagnostic"), "{text}");
    assert!(!text.contains("TARGET crates/a/src/pipeline.rs"), "{text}");
}

#[test]
fn briefing_ranks_definition_file_and_surfaces_knowledge() {
    let mut vault = Vault::new();
    let tree = "crates/a/src/pipeline.rs [lines=40] imports: use bpc_diag::Diagnostic; sigs: L1..5 pub fn with_source() -> Vec<Diagnostic> ;; L7..11 pub fn check() -> Vec<Diagnostic>\ncrates/bpc-diag/src/diagnostic.rs [lines=30] imports: use crate::span::ByteSpan; sigs: L4..8 pub struct Diagnostic { id: String }";
    for node in [
        Node::new(
            "tree-project-1",
            4,
            "Project tree #1",
            &["tree", "autosync"],
            tree,
        ),
        Node::new(
            "subsystem-diagnostics",
            3,
            "Compiler subsystem: Diagnostic and rendering",
            &["subsystem", "compiler", "diagnostics"],
            "Diagnostics live in crates/bpc-diag/src/diagnostic.rs; Diagnostic carries id, severity, span, message.",
        ),
        Node::new(
            "doc-noise-1",
            4,
            "Doc noise lines 1-2",
            &["doc", "rules", "contract"],
            "source: AGENTS/NOISE.md lines 1-2\nОбозначим множества: Src, AST, Res.",
        ),
    ] {
        let _ = vault.insert(node);
    }
    let text = briefing(&vault, "fix Diagnostic error handling", BRIEFING_LIMIT);
    assert!(text.contains("KNOW:"), "{text}");
    assert!(
        text.contains("Diagnostics live in crates/bpc-diag"),
        "{text}"
    );
    assert!(text.contains("crates/bpc-diag/src/diagnostic.rs"), "{text}");
    let definition_at = text.find("crates/bpc-diag/src/diagnostic.rs").unwrap_or(0);
    let consumer_at = text.find("crates/a/src/pipeline.rs").unwrap_or(usize::MAX);
    assert!(definition_at < consumer_at, "{text}");
    assert!(!text.contains("Обозначим"), "{text}");
}

#[test]
fn briefing_template_requires_title_match() {
    let mut vault = Vault::new();
    let _ = vault.insert(Node::new(
        "canonical-fix-noise",
        3,
        "Unrelated network card",
        &["canonical_fix", "error", "contract"],
        "if !net_addr_port_valid(addr: addr, port: port) { return NET_ERROR }",
    ));
    let text = briefing(&vault, "diagnostic failure", BRIEFING_LIMIT);
    assert!(!text.contains("TEMPLATE:"), "{text}");
}

#[test]
fn extracts_signatures_with_spans_and_attributes() {
    let source = "#[inline]\npub fn add(a: i64, b: i64) -> i64 {\n    let x = 1;\n    a + b + x\n}\n\n#[derive(Clone)]\npub(crate) struct Pair {\n    left: i64,\n    right: i64,\n}\n\nenum Kind { A, B }\n";
    let signatures = extract_signatures(source);
    assert!(
        signatures
            .iter()
            .any(|item| item.contains("pub fn add(a: i64, b: i64) -> i64"))
    );
    assert!(
        signatures
            .iter()
            .any(|item| item.contains("pub(crate) struct Pair"))
    );
    assert!(signatures.iter().any(|item| item.contains("enum Kind")));
    assert!(signatures.iter().all(|item| !item.contains("a + b")));
    let spans = extract_signature_spans(source);
    assert!(
        spans
            .iter()
            .any(|span| span.text.contains("pub fn add") && span.start == 1 && span.end == 5)
    );
    assert!(
        spans
            .iter()
            .any(|span| span.text.contains("pub(crate) struct Pair")
                && span.start == 7
                && span.end == 11)
    );
}

#[test]
fn extracts_full_struct_fields_and_enum_variants() {
    let source = "pub struct LetStmt {\n    pub keyword: LetKeyword,\n    pub name: String,\n    pub ty: Option<TypeExpr>,\n    pub init: Option<Expr>,\n}\n\npub enum UnaryOp {\n    Negate,\n    Not,\n    BitNot,\n}\n";
    let signatures = extract_signatures(source);
    assert!(signatures.iter().any(|item| {
        item.contains("pub struct LetStmt {")
            && item.contains("pub keyword: LetKeyword,")
            && item.contains("pub ty: Option<TypeExpr>,")
            && item.contains("pub init: Option<Expr>,")
    }));
    assert!(signatures.iter().any(|item| {
        item.contains("pub enum UnaryOp {")
            && item.contains("Negate,")
            && item.contains("Not,")
            && item.contains("BitNot,")
    }));
    let spans = extract_signature_spans(source);
    assert!(
        spans
            .iter()
            .any(|span| span.text.contains("enum UnaryOp") && span.end == 12)
    );
}

#[test]
fn extracts_call_graph_both_directions() {
    let outer_entry = bpc_vault::tree_entry_from_source(
        "crates/a/src/lib.rs",
        "pub fn outer() {\n    self.check_builtin_rules()\n}\n",
    );
    let helper_entry = bpc_vault::tree_entry_from_source(
        "crates/b/src/lib.rs",
        "pub fn check_builtin_rules() {\n    helper()\n}\n",
    );
    assert!(outer_entry.calls.contains("outer@1>check_builtin_rules@2"));
    assert!(
        helper_entry
            .calls
            .contains("check_builtin_rules@1>helper@2")
    );
    let dir = std::env::temp_dir().join(format!("bpc-graph-test-{}", std::process::id()));
    let a = dir.join("crates").join("a").join("src");
    let b = dir.join("crates").join("b").join("src");
    let _ = std::fs::create_dir_all(&a);
    let _ = std::fs::create_dir_all(&b);
    let _ = std::fs::write(
        a.join("lib.rs"),
        "pub fn outer() {\n    self.check_builtin_rules()\n}\n",
    );
    let _ = std::fs::write(
        b.join("lib.rs"),
        "pub fn check_builtin_rules() {\n    helper()\n}\n",
    );
    let nodes = bpc_vault::tree_nodes(&dir);
    assert!(nodes.iter().any(|node| {
        node.body.contains("crates/b/src/lib.rs [lines=3]")
            && node
                .body
                .contains("called_by: check_builtin_rules@crates/a/src/lib.rs:2")
    }));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn extracts_rust_and_bplus_imports() {
    let source = "use crate::a;\nuse crate::b::{\n    One,\n    Two,\n};\nimport \"std/mmio.bplus\"\npub fn f() {}\n";
    let imports = extract_imports(source);
    assert_eq!(imports.len(), 3);
    assert!(imports.iter().any(|item| item.contains("One, Two")));
    assert!(
        imports
            .iter()
            .any(|item| item == "import \"std/mmio.bplus\"")
    );
}

#[test]
fn context_resolves_knowledge_node_and_focuses_ecode_line() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."));
    let vault = build_vault(root);
    let node = context(&vault, "postmortem-vault-idx-atomic", 4800);
    assert!(node.contains("NODE [L3] postmortem-vault-idx-atomic"));
    assert!(node.contains("1224"));
    assert!(!node.contains("TARGET not found"));
    let code = context(&vault, "E0310", 4800);
    assert!(code.contains("NODE [L3] strict-e03xx"));
    assert!(code.contains("aggregate.rs:45"));
    assert!(!code.contains("E0335"));
    let enriched = context_in_root(root, &vault, "E0310", 7600);
    assert!(
        enriched.contains("TARGET crates/bpc-typecheck/src/checker/aggregate.rs"),
        "{enriched}"
    );
    assert!(enriched.contains("at line 45"), "{enriched}");
    assert!(enriched.contains("L45:"), "{enriched}");
}
