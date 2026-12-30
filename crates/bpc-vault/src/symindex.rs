use crate::model::Node;
use crate::scanutil::extract_enum_variants;
use crate::tree::parse_tree_entry;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SymbolRef {
    pub node: u32,
    pub start: u32,
    pub end: u32,
}

fn is_ident(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn identifier_head(token: &str) -> &str {
    let end = token.find(|ch: char| !is_ident(ch)).unwrap_or(token.len());
    token.get(..end).unwrap_or("")
}

fn symbol_name(signature: &str) -> Option<String> {
    let mut tokens = signature.split_whitespace();
    while let Some(token) = tokens.next() {
        let keyword = identifier_head(token.trim_start_matches(|ch: char| !is_ident(ch)));
        if matches!(keyword, "fn" | "struct" | "enum") {
            let next = tokens.next()?;
            let name = identifier_head(next);
            if !name.is_empty()
                && name
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_alphabetic() || ch == '_')
            {
                return Some(name.to_owned());
            }
        }
    }
    None
}

fn parse_range(signature: &str) -> Option<(u32, u32, &str)> {
    let rest = signature.strip_prefix('L')?;
    let (range, text) = rest.split_once(' ')?;
    let (start, end) = range.split_once("..")?;
    Some((start.parse::<u32>().ok()?, end.parse::<u32>().ok()?, text))
}

pub fn build(nodes: &[Node]) -> BTreeMap<String, Vec<SymbolRef>> {
    let mut map: BTreeMap<String, Vec<SymbolRef>> = BTreeMap::new();
    for (index, node) in nodes.iter().enumerate() {
        let Ok(node_ref) = u32::try_from(index) else {
            continue;
        };
        for line in node.body.lines() {
            let Some(entry) = parse_tree_entry(line) else {
                continue;
            };
            for signature in &entry.signatures {
                let Some((start, end, text)) = parse_range(signature) else {
                    continue;
                };
                let Some(name) = symbol_name(text) else {
                    continue;
                };
                let mut names = vec![name.clone()];
                if text.contains("enum ") {
                    for (variant, _) in extract_enum_variants(text, &name) {
                        names.push(variant);
                    }
                }
                for symbol in names {
                    let list = map.entry(symbol).or_default();
                    let item = SymbolRef {
                        node: node_ref,
                        start,
                        end,
                    };
                    if !list.contains(&item) {
                        list.push(item);
                    }
                }
            }
        }
    }
    map
}

fn query_tokens(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            current.push(ch);
        } else if !current.is_empty() {
            if current.chars().count() >= 3 {
                out.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        }
    }
    if current.chars().count() >= 3 {
        out.push(current);
    }
    out
}

fn lookup<'a>(
    map: &'a BTreeMap<&'a str, Vec<SymbolRef>>,
    name: &str,
) -> Option<&'a Vec<SymbolRef>> {
    if let Some(found) = map.get(name) {
        return Some(found);
    }
    map.iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value)
}

pub fn query_refs(map: &BTreeMap<&str, Vec<SymbolRef>>, raw: &str) -> Vec<SymbolRef> {
    let mut out = Vec::new();
    for token in query_tokens(raw) {
        let Some(found) = lookup(map, &token) else {
            continue;
        };
        for item in found {
            if out.len() >= 12 {
                return out;
            }
            if !out.contains(item) {
                out.push(*item);
            }
        }
    }
    out
}
