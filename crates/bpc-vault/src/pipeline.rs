use crate::model::Node;
use crate::scanutil::{collect_rs_files, extract_enum_variants, mask_line};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const MAX_TRACE_CHARS: usize = 15_000;
const LAYERS: [(&str, &str); 7] = [
    ("hir", "bpc-hir"),
    ("resolver", "bpc-resolver"),
    ("typecheck", "bpc-typecheck"),
    ("mir", "bpc-mir"),
    ("vm", "bpc-vm"),
    ("backend", "bpc-backend"),
    ("llvm", "bpc-llvm"),
];
const DEFS: [(&str, &str); 2] = [
    ("BuiltinFunction", "crates/bpc-hir/src/builtins.rs"),
    ("MirInstr", "crates/bpc-mir/src/ir.rs"),
];
const ALIASES: [(&str, &str); 1] = [("BuiltinFunction", "crates/bpc-hir/src/builtins_names.rs")];

type Hit = Option<(String, usize)>;

fn is_ident(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn code_tokens(line: &str) -> Vec<String> {
    let masked = mask_line(line);
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in masked.chars() {
        if is_ident(ch) {
            current.push(ch);
        } else {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            if ch == ':' {
                out.push(":".to_owned());
            }
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn quoted_literals(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut inside = false;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            if inside {
                current.push(ch);
            }
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            if inside {
                out.push(std::mem::take(&mut current));
            }
            inside = !inside;
            continue;
        }
        if inside {
            current.push(ch);
        }
    }
    out
}

fn layer_sources(root: &Path) -> Vec<(usize, Vec<(String, String)>)> {
    let mut out = Vec::new();
    for (layer_index, (label, crate_name)) in LAYERS.iter().enumerate() {
        let src = root.join("crates").join(crate_name).join("src");
        let mut paths = Vec::new();
        collect_rs_files(&src, &mut paths);
        let mut files = Vec::new();
        for path in paths {
            let name = path
                .file_name()
                .map_or_default(|value| value.to_string_lossy().into_owned());
            if name.contains("test") {
                continue;
            }
            let Ok(source) = fs::read_to_string(&path) else {
                continue;
            };
            let relative = path.strip_prefix(&src).unwrap_or(&path);
            let rel_text = relative.to_string_lossy().replace('\\', "/");
            files.push((format!("{label}/{rel_text}"), source));
        }
        out.push((layer_index, files));
    }
    out
}

fn owner_layer(def_path: &str) -> Option<(usize, String)> {
    let layer_index = LAYERS
        .iter()
        .position(|(_, crate_name)| def_path.starts_with(&format!("crates/{crate_name}/src/")))?;
    let marker = format!("crates/{}/src/", LAYERS[layer_index].1);
    let rel = def_path.strip_prefix(&marker)?;
    Some((layer_index, format!("{}/{}", LAYERS[layer_index].0, rel)))
}

fn alias_map(root: &Path, enum_name: &str) -> BTreeMap<String, String> {
    let Some((_, rel)) = ALIASES.iter().find(|(name, _)| *name == enum_name) else {
        return BTreeMap::new();
    };
    let Ok(source) = fs::read_to_string(root.join(rel)) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for line in source.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("Self::") else {
            continue;
        };
        let Some((variant, rhs)) = rest.split_once(" => ") else {
            continue;
        };
        let Some(first) = rhs.find('"') else {
            continue;
        };
        let tail = rhs.get(first + 1..).unwrap_or("");
        let Some(end) = tail.find('"') else {
            continue;
        };
        let alias = tail.get(..end).unwrap_or("");
        if !alias.is_empty() && !variant.is_empty() {
            out.insert(alias.to_owned(), variant.trim().to_owned());
        }
    }
    out
}

fn definition_variants(root: &Path, path: &str, enum_name: &str) -> Vec<(String, usize)> {
    let Ok(source) = fs::read_to_string(root.join(path)) else {
        return Vec::new();
    };
    extract_enum_variants(&source, enum_name)
}

fn scan_mentions(
    root: &Path,
    defs: &[(&str, &str)],
    variants: &[Vec<(String, usize)>],
) -> Vec<BTreeMap<String, [Hit; 7]>> {
    let mut hits: Vec<BTreeMap<String, [Hit; 7]>> = variants
        .iter()
        .map(|list| {
            list.iter()
                .map(|(name, _)| (name.clone(), std::array::from_fn(|_| None)))
                .collect()
        })
        .collect();
    let aliases: Vec<BTreeMap<String, String>> = defs
        .iter()
        .map(|(enum_name, _)| alias_map(root, enum_name))
        .collect();
    let mut alias_targets: BTreeMap<String, usize> = BTreeMap::new();
    for (def_index, map) in aliases.iter().enumerate() {
        for alias in map.keys() {
            alias_targets.insert(alias.clone(), def_index);
        }
    }
    for (def_index, (_, path)) in defs.iter().enumerate() {
        if let Some((layer, label)) = owner_layer(path) {
            for (name, line) in variants.get(def_index).into_iter().flatten() {
                if let Some(slots) = hits.get_mut(def_index).and_then(|map| map.get_mut(name)) {
                    slots[layer] = Some((label.clone(), *line));
                }
            }
        }
    }
    for (layer_index, files) in layer_sources(root) {
        for (rel, source) in files {
            for (line_index, line) in source.lines().enumerate() {
                let line_number = line_index + 1;
                let tokens = code_tokens(line);
                for def_index in 0..defs.len() {
                    let enum_name = defs.get(def_index).map_or("", |(name, _)| *name);
                    let mut cursor = 0_usize;
                    while cursor + 3 < tokens.len() {
                        let is_qualified = tokens.get(cursor).is_some_and(|item| item == enum_name)
                            && tokens.get(cursor + 1).is_some_and(|item| item == ":")
                            && tokens.get(cursor + 2).is_some_and(|item| item == ":");
                        if is_qualified
                            && let Some(variant) = tokens.get(cursor + 3)
                            && let Some(slots) =
                                hits.get_mut(def_index).and_then(|map| map.get_mut(variant))
                            && slots[layer_index].is_none()
                        {
                            slots[layer_index] = Some((rel.clone(), line_number));
                        }
                        cursor += 1;
                    }
                }
                if alias_targets.is_empty() {
                    continue;
                }
                for literal in quoted_literals(line) {
                    let Some(target) = alias_targets.get(&literal).copied() else {
                        continue;
                    };
                    let Some(alias_map) = aliases.get(target) else {
                        continue;
                    };
                    let Some(variant) = alias_map.get(&literal) else {
                        continue;
                    };
                    if let Some(slots) = hits.get_mut(target).and_then(|map| map.get_mut(variant))
                        && slots[layer_index].is_none()
                    {
                        slots[layer_index] = Some((rel.clone(), line_number));
                    }
                }
            }
        }
    }
    hits
}

fn trace_line(enum_name: &str, variant: &str, slots: &[Hit; 7]) -> String {
    let mut parts = vec![format!("{enum_name}::{variant}")];
    for (index, _) in LAYERS.iter().enumerate() {
        if let Some((path, line)) = slots.get(index).and_then(Option::as_ref) {
            parts.push(format!("{path}:{line}"));
        }
    }
    parts.join(" -> ")
}

fn emit_nodes(prefix: &str, title: &str, tags: &[&str], lines: &[String]) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut body = String::new();
    let mut chunk = 1_usize;
    for line in lines {
        if !body.is_empty() && body.chars().count() + line.chars().count() + 1 > MAX_TRACE_CHARS {
            let id = format!("{prefix}-{chunk}");
            let chunk_title = format!("{title} #{chunk}");
            nodes.push(Node::new(&id, 4, &chunk_title, tags, &body));
            body.clear();
            chunk += 1;
        }
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(line);
    }
    if !body.is_empty() {
        let id = format!("{prefix}-{chunk}");
        let chunk_title = format!("{title} #{chunk}");
        nodes.push(Node::new(&id, 4, &chunk_title, tags, &body));
    }
    nodes
}
mod pipeline_ext1;
pub use self::pipeline_ext1::*;
