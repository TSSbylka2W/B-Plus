use super::{decompose_task, module_count};
use crate::verify_pool_types::CodeLanguage;

#[test]
fn decomposes_generic_explicit_modules_into_dependency_dag() {
    let dag = decompose_task(
        "module parser_tokens: next_token; module parser: parse_value, parse_expression depends on parser_tokens",
        CodeLanguage::Rust,
    );
    assert_eq!(module_count(&dag), 2);
    assert_eq!(dag.modules[0].path, "src/parser_tokens.rs");
    assert!(!dag.workspace);
    assert_eq!(
        dag.modules[1].dependencies,
        vec!["parser_tokens".to_owned()]
    );
    assert!(dag.validate().is_empty(), "{:?}", dag.validate());
    assert_eq!(
        dag.topological_order(),
        vec!["parser_tokens".to_owned(), "parser".to_owned()]
    );
}

#[test]
fn splits_large_module_to_respect_file_budget() {
    let dag = decompose_task("module math_ops: a, b, c, d, e", CodeLanguage::BPlus);
    assert_eq!(module_count(&dag), 2);
    assert!(dag.validate().is_empty(), "{:?}", dag.validate());
}

#[test]
fn writes_multi_file_scaffold_within_limits() {
    let dag = decompose_task("module math_ops: a, b, c, d, e", CodeLanguage::Rust);
    let files = dag.scaffold_files();
    assert_eq!(files.len(), 2);
    for (path, source) in &files {
        assert!(path.starts_with("src/"));
        assert!(source.lines().count() <= super::MAX_FILE_LINES);
        assert!(source.contains("pub fn "));
    }
    let root = std::env::temp_dir().join(format!("bpc-dag-{}", std::process::id()));
    let result = dag.write_files(&root);
    assert!(result.is_ok());
    let Ok(written) = result else {
        return;
    };
    assert_eq!(written.len(), 2);
    for path in &written {
        assert!(root.join(path).exists());
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn rejects_cycles_and_missing_dependencies() {
    let dag = decompose_task(
        "module a: x depends on b; module b: y depends on a; module c: z depends on missing",
        CodeLanguage::Rust,
    );
    let errors = dag.validate();
    assert!(errors.iter().any(|item| item.contains("cycle")));
    assert!(errors.iter().any(|item| item.contains("missing")));
}

#[test]
fn decomposes_crate_sections_into_workspace_paths() {
    let prompt = "crate core_ops:\nmodule base_ops: add(a: i64, b: i64) -> i64: return a + b\ncrate top_ops:\nmodule top_ops: entry(a: i64, b: i64) -> i64: return add(a, b) depends on base_ops";
    let dag = decompose_task(prompt, CodeLanguage::Rust);
    assert!(dag.workspace);
    assert_eq!(module_count(&dag), 2);
    assert_eq!(dag.modules[0].crate_name, "core_ops");
    assert_eq!(dag.modules[0].path, "crates/core_ops/src/base_ops.rs");
    assert_eq!(dag.modules[1].crate_name, "top_ops");
    assert_eq!(dag.modules[1].path, "crates/top_ops/src/top_ops.rs");
}
