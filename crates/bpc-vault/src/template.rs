use crate::model::{Node, Vault};
use crate::ranking::score_text;
use crate::text::clip_chars;
use std::collections::BTreeSet;

fn template_line(body: &str) -> Option<String> {
    for raw in body.lines() {
        let line = raw.trim();
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with("```")
            || line.starts_with("source:")
            || line.starts_with("Related:")
            || line.starts_with("links:")
            || line.starts_with("tags:")
        {
            continue;
        }
        let code_like = line.starts_with("fn ")
            || line.starts_with("pub fn ")
            || line.starts_with("pub(crate) fn ")
            || line.starts_with("pub(super) fn ")
            || line.starts_with("pure fn ")
            || line.starts_with("async fn ")
            || line.starts_with("const fn ")
            || line.starts_with("struct ")
            || line.starts_with("pub struct ")
            || line.starts_with("enum ")
            || line.starts_with("pub enum ")
            || line.starts_with("impl ")
            || line.starts_with("#[");
        if code_like {
            return Some(clip_chars(line, 170));
        }
    }
    None
}

fn rule_like(node: &Node) -> bool {
    if node.id.starts_with("doc-") || node.id.starts_with("strict-") {
        return false;
    }
    node.layer == 3
        || node.tags.iter().any(|tag| {
            matches!(
                tag.as_str(),
                "pattern" | "canonical_fix" | "rules" | "contract"
            )
        })
}

pub fn relevant_template(
    vault: &Vault,
    terms: &BTreeSet<String>,
    include_sandbox: bool,
) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    for node in &vault.nodes {
        if node.id.starts_with("tree-project-") || !rule_like(node) {
            continue;
        }
        if node.layer >= 6 && !include_sandbox {
            continue;
        }
        let title_score = score_text(terms, &node.title);
        if title_score == 0 {
            continue;
        }
        let score = title_score * 4
            + score_text(terms, &node.tags.join(" ")) * 2
            + score_text(terms, &node.body);
        let Some(snippet) = template_line(&node.body) else {
            continue;
        };
        if best.as_ref().is_none_or(|(top, _)| score > *top) {
            best = Some((score, snippet));
        }
    }
    best.map(|(_, snippet)| snippet)
}

#[cfg(test)]
mod tests {
    use super::relevant_template;
    use crate::model::{Node, Vault};
    use std::collections::BTreeSet;

    #[test]
    fn skips_shell_commands_and_returns_code_declarations() {
        let mut vault = Vault::new();
        let terms = BTreeSet::from(["build".to_owned()]);
        let _ = vault.insert(Node::new(
            "rule-build",
            3,
            "Build rule",
            &[],
            "cargo build -p bpc-cli\nbpc check x",
        ));
        assert_eq!(relevant_template(&vault, &terms, false), None);
        let _ = vault.insert(Node::new(
            "rule-fn",
            3,
            "Build fn",
            &[],
            "pub fn build() -> i32 {\n 1\n}",
        ));
        assert_eq!(
            relevant_template(&vault, &terms, false).as_deref(),
            Some("pub fn build() -> i32 {")
        );
    }
}
