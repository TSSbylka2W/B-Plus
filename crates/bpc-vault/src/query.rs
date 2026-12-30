use crate::bitplane::BitPlane;
use crate::corpus::{CORE_LAYERS, effective_layers};
use crate::focus::render_tree_focus;
use crate::search::rank_nodes;
use crate::store::{NodeRef, VaultRef, node_ref_links};
use crate::symindex::{SymbolRef, query_refs};
use crate::text::clip_chars;
use crate::traceview::find_trace_hits_ref;
use std::time::{SystemTime, UNIX_EPOCH};

const BYTES_PER_TOKEN: usize = 4;
pub const DEFAULT_BUDGET: usize = 1800;

#[derive(Clone, Copy, Debug)]
pub struct QueryOptions {
    pub layers: u8,
    pub budget: usize,
}

impl Default for QueryOptions {
    fn default() -> Self {
        Self {
            layers: CORE_LAYERS,
            budget: DEFAULT_BUDGET,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Slice {
    pub text: String,
    pub selected: Vec<String>,
    pub used_tokens: usize,
    pub truncated: bool,
}

fn layer_mask(view: &VaultRef<'_>, layers: u8) -> BitPlane {
    let mut mask = BitPlane::empty();
    for (index, plane) in view.layer_index.iter().enumerate() {
        if layers & (1_u8 << index) != 0 {
            mask.union_assign(plane);
        }
    }
    mask
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn expand_links(view: &VaultRef<'_>, ranked: &[usize], mask: &BitPlane) -> Vec<usize> {
    let mut selected: Vec<usize> = ranked.to_vec();
    let mut linked = Vec::new();
    for index in ranked.iter().take(3) {
        let Some(node) = view.nodes.get(*index) else {
            continue;
        };
        for link in node_ref_links(node) {
            if let Some(target) = view.nodes.iter().position(|candidate| {
                candidate.id == link || candidate.title.eq_ignore_ascii_case(&link)
            }) && mask.contains(target)
                && !selected.contains(&target)
            {
                linked.push(target);
            }
        }
    }
    linked.sort_unstable();
    linked.dedup();
    linked.truncate(3);
    selected.extend(linked);
    selected
}

fn ecode_terms(raw_query: &str) -> Vec<String> {
    crate::text::occurrences(raw_query)
        .into_iter()
        .filter(|term| {
            let bytes = term.as_bytes();
            bytes.len() == 5
                && bytes.starts_with(b"e0")
                && bytes.iter().skip(2).all(u8::is_ascii_digit)
        })
        .collect()
}

fn ecode_focus(body: &str, codes: &[String]) -> Option<String> {
    if codes.is_empty() {
        return None;
    }
    let lines: Vec<&str> = body
        .lines()
        .filter(|line| {
            let lower = line.to_lowercase();
            codes.iter().any(|code| lower.contains(code.as_str()))
        })
        .collect();
    if lines.is_empty() {
        None
    } else {
        Some(clip_chars(&lines.join("\n"), 1200))
    }
}

fn render_node(node: &NodeRef<'_>, raw_query: &str, refs: &[SymbolRef]) -> Option<String> {
    let links = node_ref_links(node);
    let link_line = if links.is_empty() {
        String::new()
    } else {
        format!("\nlinks: {}", links.join(", "))
    };
    let codes = ecode_terms(raw_query);
    let body = if node.id.starts_with("tree-project-") {
        render_tree_focus(node, raw_query, refs)?
    } else {
        ecode_focus(node.body, &codes).unwrap_or_else(|| node.body.to_owned())
    };
    Some(format!(
        "## [L{}] {} - {}\ntags: {}\n{}{}\n",
        node.layer, node.id, node.title, node.tags, body, link_line
    ))
}

fn trace_section(view: &VaultRef<'_>, raw_query: &str) -> (String, Vec<String>) {
    let hits = find_trace_hits_ref(view, raw_query, 3);
    if hits.is_empty() {
        return (String::new(), Vec::new());
    }
    let mut text = String::from("PIPELINE TRACE (surgical):\n");
    let mut selected = Vec::new();
    for hit in &hits {
        text.push_str("TRACE: ");
        text.push_str(&hit.line);
        text.push('\n');
        if let Some(sig) = hit.sigs.first() {
            text.push_str("  sig: ");
            text.push_str(&clip_chars(sig, 200));
            text.push('\n');
        }
        if !selected.iter().any(|id| id == &hit.node_id) {
            selected.push(hit.node_id.clone());
        }
    }
    (text, selected)
}

fn signal_words(tokens: &[String]) -> Vec<String> {
    tokens
        .iter()
        .map(|token| token.to_lowercase())
        .filter(|token| token.chars().count() >= 4 && !crate::text::is_stopword(token))
        .collect()
}

pub fn query_ref(view: &VaultRef<'_>, query: &str, options: QueryOptions) -> Slice {
    let layers = effective_layers(options.layers, query);
    let mask = layer_mask(view, layers);
    let direct_refs = query_refs(&view.symbol_index, query);
    let mut order: Vec<usize> = Vec::new();
    for index in crate::ident::tree_hits(view, &mask, query) {
        if !order.contains(&index) {
            order.push(index);
        }
    }
    let ranked = rank_nodes(view, &mask, query, unix_now());
    for index in ranked {
        if !order.contains(&index) {
            order.push(index);
        }
    }
    for item in &direct_refs {
        let index = usize::try_from(item.node).unwrap_or(usize::MAX);
        if index < view.nodes.len() && mask.contains(index) && !order.contains(&index) {
            order.push(index);
        }
    }
    let order = if ecode_terms(query).is_empty() {
        expand_links(view, &order, &mask)
    } else {
        order
    };
    let budget_chars = options.budget.max(1).saturating_mul(BYTES_PER_TOKEN);
    let header = format!(
        "# B-Plus 7D Vault Slice\nlayers: {layers} (0x{layers:02x}) budget: {}\n",
        options.budget
    );
    let mut text = header;
    let (trace_text, mut selected) = trace_section(view, query);
    let mut truncated = false;
    if !trace_text.is_empty() {
        let remaining = budget_chars.saturating_sub(text.len());
        if trace_text.len() <= remaining {
            text.push_str(&trace_text);
        } else {
            text.push_str(&clip_chars(&trace_text, remaining.max(1)));
            truncated = true;
        }
    }
    let mut had_node = !selected.is_empty();
    let mut tree_selected = 0_usize;
    let signals = crate::queryboost::signals(query);
    let signal_tokens = signal_words(&signals.tokens);
    for index in order {
        let Some(node) = view.nodes.get(index) else {
            continue;
        };
        if node.id.starts_with("pipeline-") {
            continue;
        }
        if node.id.starts_with("doc-") && signals.rust && !signal_tokens.is_empty() {
            let lower = node.body.to_lowercase();
            if !signal_tokens.iter().any(|token| lower.contains(token)) {
                continue;
            }
        }
        let is_tree = node.id.starts_with("tree-project-");
        if is_tree && tree_selected >= 2 {
            continue;
        }
        let refs: Vec<SymbolRef> = direct_refs
            .iter()
            .filter(|item| usize::try_from(item.node).ok() == Some(index))
            .copied()
            .collect();
        let Some(block) = render_node(node, query, &refs) else {
            continue;
        };
        if text.len() + block.len() > budget_chars && had_node {
            truncated = true;
            continue;
        }
        if !had_node && block.len() > budget_chars.saturating_sub(text.len()) {
            let remaining = budget_chars.saturating_sub(text.len()).max(1);
            text.push_str(&clip_chars(&block, remaining));
            selected.push(node.id.to_owned());
            truncated = true;
            break;
        }
        text.push('\n');
        text.push_str(&block);
        selected.push(node.id.to_owned());
        if is_tree {
            tree_selected += 1;
        }
        had_node = true;
    }
    let used_tokens = text.len().div_ceil(BYTES_PER_TOKEN);
    Slice {
        text,
        selected,
        used_tokens,
        truncated,
    }
}

fn fallback_briefing(vault: &crate::model::Vault, raw_query: &str) -> Slice {
    let summary = crate::briefing::briefing(vault, raw_query, crate::briefing::BRIEFING_LIMIT);
    let text = format!(
        "# B-Plus 7D Vault Slice\nno nodes matched query; returning project briefing fallback.\n\n{summary}"
    );
    let used_tokens = text.len().div_ceil(BYTES_PER_TOKEN);
    Slice {
        text,
        selected: Vec::new(),
        used_tokens,
        truncated: false,
    }
}
mod query_ext1;
pub use self::query_ext1::*;
