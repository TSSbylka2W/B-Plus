use bpc_vault::{Vault, parse_tree_header, query_identifiers, signature_range};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const CODE_BUDGET: usize = 2200;
const MAX_FILES: usize = 2;
const MAX_FUNCS: usize = 2;
const MAX_FUNC_LINES: usize = 40;

fn push_term(out: &mut Vec<String>, word: &str) {
    if word.chars().count() >= 3 && !out.iter().any(|item| item == word) {
        out.push(word.to_owned());
    }
}

fn query_terms(query: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in query.split(|ch: char| !ch.is_ascii_alphanumeric()) {
        push_term(&mut out, &word.to_ascii_lowercase());
    }
    for identifier in query_identifiers(query) {
        push_term(&mut out, &identifier);
        for part in identifier.split(['_', '/', '\\', '.']) {
            push_term(&mut out, part);
        }
    }
    out
}

fn file_stem(path: &str) -> String {
    let base = path.rsplit_once('/').map_or(path, |(_, name)| name);
    base.split_once('.')
        .map_or(base, |(stem, _)| stem)
        .to_owned()
}

struct Candidate {
    path: String,
    signatures: Vec<String>,
    score: usize,
}

fn collect_candidates(vault: &Vault, identifiers: &[String], terms: &[String]) -> Vec<Candidate> {
    let mut best: BTreeMap<String, Candidate> = BTreeMap::new();
    for node in &vault.nodes {
        if !node.id.starts_with("tree-project-") {
            continue;
        }
        for line in node.body.lines() {
            let Some(entry) = parse_tree_header(line) else {
                continue;
            };
            let path = entry.path.to_lowercase();
            let stem = file_stem(&path);
            let joined = entry.signatures.join("\n").to_lowercase();
            let mut score = 0_usize;
            for identifier in identifiers {
                if path.contains(identifier.as_str()) {
                    score += 8;
                }
                if stem == *identifier {
                    score += 20;
                }
                if joined.contains(identifier.as_str()) {
                    score += 3;
                }
            }
            for term in terms {
                if path.contains(term.as_str()) {
                    score += 2;
                }
                if joined.contains(term.as_str()) {
                    score += 1;
                }
            }
            if score == 0 {
                continue;
            }
            let replace = best
                .get(&entry.path)
                .is_none_or(|current| score > current.score);
            if replace {
                best.insert(
                    entry.path.clone(),
                    Candidate {
                        path: entry.path,
                        signatures: entry.signatures,
                        score,
                    },
                );
            }
        }
    }
    let mut candidates: Vec<Candidate> = best.into_values().collect();
    candidates.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.path.cmp(&right.path))
    });
    candidates.truncate(MAX_FILES);
    candidates
}

fn signature_score(signature: &str, identifiers: &[String], terms: &[String]) -> usize {
    let lower = signature.to_lowercase();
    let mut score = 0_usize;
    for identifier in identifiers {
        if lower.contains(identifier.as_str()) {
            score += 8;
        }
    }
    for term in terms {
        if lower.contains(term.as_str()) {
            score += 1;
        }
    }
    score
}

fn pick_signatures(
    candidate: &Candidate,
    identifiers: &[String],
    terms: &[String],
) -> Vec<(usize, usize)> {
    let mut scored: Vec<(usize, usize, usize)> = candidate
        .signatures
        .iter()
        .filter_map(|signature| {
            let (start, end) = signature_range(signature)?;
            Some((signature_score(signature, identifiers, terms), start, end))
        })
        .filter(|(score, _, _)| *score > 0)
        .collect();
    scored.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    scored.truncate(MAX_FUNCS);
    scored.sort_by_key(|(_, start, _)| *start);
    scored
        .into_iter()
        .map(|(_, start, end)| (start, end))
        .collect()
}

fn push_limited(out: &mut String, text: &str) -> bool {
    let used = out.chars().count();
    let available = CODE_BUDGET.saturating_sub(used);
    let need = text.chars().count();
    if need <= available {
        out.push_str(text);
        return true;
    }
    if available > 12 {
        out.push_str(&text.chars().take(available).collect::<String>());
    }
    false
}

fn append_functions(
    out: &mut String,
    root: &Path,
    candidate: &Candidate,
    identifiers: &[String],
    terms: &[String],
) -> bool {
    let ranges = pick_signatures(candidate, identifiers, terms);
    if ranges.is_empty() {
        return false;
    }
    let Ok(source) = fs::read_to_string(root.join(&candidate.path)) else {
        return false;
    };
    let lines: Vec<&str> = source.lines().collect();
    let mut added = false;
    for (start, end) in ranges {
        let capped_end = end.min(start.saturating_add(MAX_FUNC_LINES - 1));
        let header = format!("## {} [L{start}..{capped_end}]\n", candidate.path);
        if !push_limited(out, &header) {
            break;
        }
        added = true;
        for line_no in start..=capped_end {
            let Some(raw) = lines.get(line_no.saturating_sub(1)) else {
                break;
            };
            if raw.trim().is_empty() {
                continue;
            }
            let row = format!("L{line_no}: {raw}\n");
            if !push_limited(out, &row) {
                return added;
            }
        }
    }
    added
}

pub fn append_code(vault: &Vault, root: &Path, query: &str, text: &mut String) {
    let identifiers = query_identifiers(query);
    let terms = query_terms(query);
    if identifiers.is_empty() && terms.is_empty() {
        return;
    }
    let candidates = collect_candidates(vault, &identifiers, &terms);
    if candidates.is_empty() {
        return;
    }
    let mut out = String::from("AUTO CODE (tree-project, budget 2200 chars):\n");
    let mut added = false;
    for candidate in &candidates {
        if append_functions(&mut out, root, candidate, &identifiers, &terms) {
            added = true;
        }
        if out.chars().count() >= CODE_BUDGET {
            break;
        }
    }
    if added {
        text.push_str("\n\n");
        text.push_str(&out);
    }
}

#[cfg(test)]
mod tests {
    use super::append_code;
    use bpc_vault::build_vault;
    use std::path::PathBuf;

    fn workspace_root() -> PathBuf {
        let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        root.pop();
        root.pop();
        root
    }

    #[test]
    fn injects_real_function_code_within_budget() {
        let root = workspace_root();
        let vault = build_vault(&root);
        let mut text = String::new();
        append_code(&vault, &root, "emit_vector_simd_ops", &mut text);
        assert!(text.contains("AUTO CODE"), "{text}");
        assert!(text.contains("emit_vector_simd_ops.rs"), "{text}");
        assert!(text.contains("emit_simd_cmpeq_sse"), "{text}");
        assert!(text.contains('L'), "{text}");
        assert!(text.chars().count() <= 2205, "{}", text.chars().count());
    }
}
