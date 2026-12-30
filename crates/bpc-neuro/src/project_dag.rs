use crate::verify_pool_types::CodeLanguage;
use std::path::Path;

pub const MAX_FILE_LINES: usize = 300;
pub const MAX_FUNCTION_LINES: usize = 100;
pub(crate) const MAX_FUNCTIONS_PER_FILE: usize = MAX_FILE_LINES / MAX_FUNCTION_LINES;

pub use crate::project_dag_build::decompose_task;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FunctionNode {
    pub name: String,
    pub responsibility: String,
    pub budget_lines: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModuleNode {
    pub name: String,
    pub path: String,
    pub responsibility: String,
    pub dependencies: Vec<String>,
    pub functions: Vec<FunctionNode>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectDag {
    pub language: CodeLanguage,
    pub modules: Vec<ModuleNode>,
}

pub fn module_count(dag: &ProjectDag) -> usize {
    dag.modules.len()
}

fn visit_cycle(
    name: &str,
    dag: &ProjectDag,
    visiting: &mut Vec<String>,
    visited: &mut Vec<String>,
) -> bool {
    if visiting.iter().any(|item| item == name) {
        return true;
    }
    if visited.iter().any(|item| item == name) {
        return false;
    }
    visiting.push(name.to_owned());
    if let Some(node) = dag.modules.iter().find(|module| module.name == name) {
        for dep in &node.dependencies {
            if visit_cycle(dep, dag, visiting, visited) {
                return true;
            }
        }
    }
    visiting.retain(|item| item != name);
    visited.push(name.to_owned());
    false
}

impl ProjectDag {
    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        let mut names: Vec<&str> = self.modules.iter().map(|node| node.name.as_str()).collect();
        names.sort_unstable();
        for pair in names.windows(2) {
            if pair[0] == pair[1] {
                errors.push(format!("duplicate module {}", pair[0]));
            }
        }
        for node in &self.modules {
            if node.functions.is_empty() {
                errors.push(format!("module {} has no functions", node.name));
            }
            if node.functions.len() > MAX_FUNCTIONS_PER_FILE {
                errors.push(format!(
                    "module {} exceeds {MAX_FUNCTIONS_PER_FILE} functions per file",
                    node.name
                ));
            }
            let budget: usize = node.functions.iter().map(|item| item.budget_lines).sum();
            if budget > MAX_FILE_LINES {
                errors.push(format!(
                    "module {} budget {budget} exceeds {MAX_FILE_LINES} lines",
                    node.name
                ));
            }
            for dep in &node.dependencies {
                if !self.modules.iter().any(|item| item.name == *dep) {
                    errors.push(format!("module {} depends on missing {dep}", node.name));
                }
            }
            let mut fn_names: Vec<&str> = node
                .functions
                .iter()
                .map(|item| item.name.as_str())
                .collect();
            fn_names.sort_unstable();
            for pair in fn_names.windows(2) {
                if pair[0] == pair[1] {
                    errors.push(format!("module {} has duplicate function {}", node.name, pair[0]));
                }
            }
        }
        let mut visiting = Vec::new();
        let mut visited = Vec::new();
        for node in &self.modules {
            if visit_cycle(&node.name, self, &mut visiting, &mut visited) {
                errors.push(format!("dependency cycle involving {}", node.name));
            }
        }
        errors
    }

    pub fn topological_order(&self) -> Vec<String> {
        let mut visited = Vec::new();
        let mut order = Vec::new();
        for node in &self.modules {
            self.visit_order(&node.name, &mut visited, &mut order);
        }
        order
    }

    fn visit_order(&self, name: &str, visited: &mut Vec<String>, order: &mut Vec<String>) {
        if visited.iter().any(|item| item == name) {
            return;
        }
        visited.push(name.to_owned());
        if let Some(node) = self.modules.iter().find(|module| module.name == name) {
            for dep in &node.dependencies {
                self.visit_order(dep, visited, order);
            }
            order.push(name.to_owned());
        }
    }

    pub fn plan_lines(&self) -> Vec<String> {
        let mut out = vec![format!(
            "modules={} order={}",
            self.modules.len(),
            self.topological_order().join(",")
        )];
        for node in &self.modules {
            out.push(format!(
                "module={} path={} funcs={} deps={}",
                node.name,
                node.path,
                node.functions
                    .iter()
                    .map(|item| item.name.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
                node.dependencies.join(",")
            ));
        }
        out
    }

    pub fn scaffold_files(&self) -> Vec<(String, String)> {
        self.modules
            .iter()
            .map(|node| {
                let mut lines = Vec::new();
                for item in &node.functions {
                    match self.language {
                        CodeLanguage::Rust => {
                            lines.push(format!("pub fn {}() -> i64 {{", item.name));
                            lines.push("    0".to_owned());
                            lines.push("}".to_owned());
                        }
                        CodeLanguage::BPlus => {
                            lines.push(format!("fn {}() -> i64 {{", item.name));
                            lines.push("    return 0".to_owned());
                            lines.push("}".to_owned());
                        }
                    }
                    lines.push(String::new());
                }
                while lines.last().is_some_and(String::is_empty) {
                    lines.pop();
                }
                (node.path.clone(), format!("{}\n", lines.join("\n")))
            })
            .collect()
    }

    pub fn write_files(&self, root: &Path) -> Result<Vec<String>, String> {
        let errors = self.validate();
        if let Some(first) = errors.first() {
            return Err(first.clone());
        }
        let mut written = Vec::new();
        for (path, source) in self.scaffold_files() {
            let target = root.join(&path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| format!("{}: {error}", parent.display()))?;
            }
            std::fs::write(&target, source)
                .map_err(|error| format!("{}: {error}", target.display()))?;
            written.push(path);
        }
        Ok(written)
    }
}

#[cfg(test)]
mod tests {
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
        assert_eq!(dag.modules[1].dependencies, vec!["parser_tokens".to_owned()]);
        assert!(dag.validate().is_empty(), "{:?}", dag.validate());
        assert_eq!(
            dag.topological_order(),
            vec!["parser_tokens".to_owned(), "parser".to_owned()]
        );
    }

    #[test]
    fn splits_large_module_to_respect_file_budget() {
        let dag = decompose_task(
            "module math_ops: a, b, c, d, e",
            CodeLanguage::BPlus,
        );
        assert_eq!(module_count(&dag), 2);
        assert!(dag.validate().is_empty(), "{:?}", dag.validate());
    }

    #[test]
    fn writes_multi_file_scaffold_within_limits() {
        let dag = decompose_task(
            "module math_ops: a, b, c, d, e",
            CodeLanguage::Rust,
        );
        let files = dag.scaffold_files();
        assert_eq!(files.len(), 2);
        for (path, source) in &files {
            assert!(path.starts_with("src/"));
            assert!(source.lines().count() <= super::MAX_FILE_LINES);
            assert!(source.contains("pub fn "));
        }
        let root = std::env::temp_dir().join(format!("bpc-dag-{}", std::process::id()));
        let written = dag.write_files(&root).expect("write");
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
}
