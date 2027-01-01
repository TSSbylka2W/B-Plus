use crate::model::Node;
use crate::scanutil::{collect_rs_files, line_of};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const STAGES: [(&str, &str, &str, &str); 9] = [
    ("Src", "bpc-lexer", "src/lexer.rs", "fn lex"),
    (
        "AST",
        "bpc-parser",
        "src/parser_entry.rs",
        "pub fn parse_program",
    ),
    (
        "Res",
        "bpc-resolver",
        "src/resolver/mod.rs",
        "pub fn resolve_program",
    ),
    (
        "Chk",
        "bpc-typecheck",
        "src/checker/mod.rs",
        "pub fn check_program",
    ),
    (
        "SA",
        "bpc-strict",
        "src/checker/mod.rs",
        "pub fn check_strict",
    ),
    ("HIR", "bpc-hir", "src/lower/mod.rs", "pub fn lower_program"),
    ("BIR", "bpc-bir", "src/lower/mod.rs", "pub fn lower_program"),
    ("MIR", "bpc-mir", "src/opt.rs", "pub fn optimize_program"),
    (
        "Backend",
        "bpc-backend",
        "src/codegen.rs",
        "pub fn compile_elf",
    ),
];

const GRAMMAR: [(&str, &str, &str); 7] = [
    (
        "Global capability",
        "crates/bpc-strict/src/checker/rules/capabilities_kind.rs",
        "\"Global\" => Some(Self::Global)",
    ),
    (
        "Named arguments",
        "crates/bpc-parser/src/ast/expr.rs",
        "pub type NamedArguments",
    ),
    (
        "When expression",
        "crates/bpc-parser/src/parser/expr_when.rs",
        "parse_when_expression",
    ),
    (
        "Early returns and branches",
        "crates/bpc-strict/src/checker/rules/hard_style/duplicate_branch.rs",
        "E0558",
    ),
    (
        "Range types",
        "crates/bpc-parser/src/parser/ty_range.rs",
        "parse_range_suffix",
    ),
    (
        "Memory and pointers",
        "crates/bpc-strict/src/checker/rules/hard_style/alloc.rs",
        "E0520",
    ),
    (
        "Strict error catalog E0520-E0580",
        "crates/bpc-cli/src/explain_hard_style_ext.rs",
        "E0580",
    ),
];

fn crate_files(root: &Path, crate_name: &str) -> usize {
    let mut files = Vec::new();
    collect_rs_files(
        &root.join("crates").join(crate_name).join("src"),
        &mut files,
    );
    files.len()
}

fn stage_line(root: &Path, stage: &str, crate_name: &str, file: &str, marker: &str) -> String {
    let relative = format!("crates/{crate_name}/{file}");
    let source = fs::read_to_string(root.join(&relative)).unwrap_or_default();
    let symbol = line_of(&source, marker).map_or_else(
        || format!("{relative} (missing `{marker}`)"),
        |line| format!("{relative}:{line} `{marker}`"),
    );
    format!(
        "- {stage}: {crate_name} -> {symbol} (rs_files={})",
        crate_files(root, crate_name)
    )
}

fn grammar_line(root: &Path, name: &str, relative: &str, marker: &str) -> String {
    let source = fs::read_to_string(root.join(relative)).unwrap_or_default();
    let location = line_of(&source, marker).map_or_else(
        || format!("{relative} (missing)"),
        |line| format!("{relative}:{line}"),
    );
    format!("- {name}: {location} `{marker}`")
}

pub fn self_map_nodes(root: &Path) -> Vec<Node> {
    let mut pipeline = String::from(
        "Self-compiler pipeline map (Src -> AST -> Res -> Chk -> SA -> HIR -> BIR -> MIR -> Backend):",
    );
    for (stage, crate_name, file, marker) in STAGES {
        let _ = write!(
            pipeline,
            "\n{}",
            stage_line(root, stage, crate_name, file, marker)
        );
    }
    pipeline.push_str(
        "\nError map: strict-e0xxx nodes carry every E0xxx code with exact Rust file:line and hint; bpc explain <E-code> resolves stage and fix; queries for E05xx prioritize bpc-strict rules.",
    );
    let mut grammar = String::from(
        "Live B-Plus grammar contract indexed from compiler sources (synced with lexer/parser/strict):",
    );
    for (name, relative, marker) in GRAMMAR {
        let _ = write!(grammar, "\n{}", grammar_line(root, name, relative, marker));
    }
    grammar.push_str(
        "\nSurface rules: Global capability annotation on privileged parameters; named arguments `param: value`; when expressions with otherwise fallback; early returns without else chains; one #[init_alloc] arena; strict E0520-E0580 diagnostics enforced before codegen.",
    );
    vec![
        Node::new(
            "self-compiler-map",
            4,
            "Self-Compiler Map: pipeline stages, crates and E-code anchors",
            &[
                "self-compiler",
                "compiler-map",
                "pipeline",
                "autosync",
                "architecture",
                "errors",
            ],
            &pipeline,
        ),
        Node::new(
            "self-bplus-grammar",
            1,
            "B-Plus grammar contract: Global, named arguments, when, early returns",
            &[
                "self-compiler",
                "grammar",
                "bplus",
                "when",
                "global",
                "autosync",
            ],
            &grammar,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::self_map_nodes;
    use std::fs;

    #[test]
    fn builds_pipeline_and_grammar_nodes() {
        let root = std::env::temp_dir().join(format!("bpc-self-map-{}", std::process::id()));
        let lexer = root.join("crates/bpc-lexer/src");
        let _ = fs::create_dir_all(&lexer);
        let _ = fs::write(
            lexer.join("lexer.rs"),
            "impl Lexer { pub fn lex(self) {} }\n",
        );
        let nodes = self_map_nodes(&root);
        assert!(nodes.iter().any(|node| node.id == "self-compiler-map"));
        assert!(nodes.iter().any(|node| node.id == "self-bplus-grammar"));
        assert!(
            nodes
                .iter()
                .any(|node| node.body.contains("bpc-lexer/src/lexer.rs:1"))
        );
        let _ = fs::remove_dir_all(&root);
    }
}
