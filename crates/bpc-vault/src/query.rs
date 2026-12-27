use crate::bitplane::BitPlane;
use crate::model::tokenize;
use crate::store::{NodeRef, VaultRef, node_ref_links};

const BYTES_PER_TOKEN: usize = 4;

#[derive(Clone, Copy, Debug)]
pub struct QueryOptions {
    pub layers: u8,
    pub budget: usize,
}

impl Default for QueryOptions {
    fn default() -> Self {
        Self {
            layers: 127,
            budget: 4000,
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
            mask.union_assign(*plane);
        }
    }
    mask
}

fn token_union(view: &VaultRef<'_>, tokens: &[String]) -> BitPlane {
    let mut mask = BitPlane::empty();
    for token in tokens {
        if let Some(plane) = view.token_index.get(token.as_str()) {
            mask.union_assign(*plane);
        }
    }
    mask
}

fn score_nodes(
    view: &VaultRef<'_>,
    mask: BitPlane,
    tokens: &[String],
    raw_query: &str,
) -> Vec<(usize, usize)> {
    let needle = raw_query.trim().to_ascii_lowercase();
    let mut ranked = Vec::new();
    for index in mask.iter() {
        let Some(node) = view.nodes.get(index) else {
            continue;
        };
        let mut score = 0_usize;
        for token in tokens {
            if let Some(plane) = view.token_index.get(token.as_str())
                && plane.contains(index)
            {
                score += 1;
            }
            let lower_title = node.title.to_ascii_lowercase();
            if lower_title.contains(token) {
                score += 2;
            }
            if node.id.to_ascii_lowercase().contains(token) {
                score += 3;
            }
        }
        if !needle.is_empty()
            && (node.body.to_ascii_lowercase().contains(&needle)
                || node.title.to_ascii_lowercase().contains(&needle))
        {
            score += 2;
        }
        if score > 0 || tokens.is_empty() {
            ranked.push((index, score));
        }
    }
    ranked.sort_by(|left, right| {
        right
            .1
            .cmp(&left.1)
            .then_with(|| {
                let left_layer = view.nodes.get(left.0).map_or(7, |node| node.layer);
                let right_layer = view.nodes.get(right.0).map_or(7, |node| node.layer);
                left_layer.cmp(&right_layer)
            })
            .then_with(|| left.0.cmp(&right.0))
    });
    ranked
}

fn expand_links(view: &VaultRef<'_>, ranked: &[(usize, usize)], mask: BitPlane) -> Vec<usize> {
    let mut selected: Vec<usize> = ranked.iter().map(|entry| entry.0).collect();
    let mut linked = Vec::new();
    for index in &selected {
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
    selected.extend(linked);
    selected
}

fn render_node(node: &NodeRef<'_>) -> String {
    let links = node_ref_links(node);
    let link_line = if links.is_empty() {
        String::new()
    } else {
        format!("\nlinks: {}", links.join(", "))
    };
    format!(
        "## [L{}] {} - {}\ntags: {}\n{}{}\n",
        node.layer, node.id, node.title, node.tags, node.body, link_line
    )
}

pub fn query_ref(view: &VaultRef<'_>, query: &str, options: QueryOptions) -> Slice {
    let layers = if options.layers == 0 {
        127
    } else {
        options.layers & 127
    };
    let mask = layer_mask(view, layers);
    let tokens = tokenize(query);
    let _ = token_union(view, &tokens);
    let ranked = score_nodes(view, mask, &tokens, query);
    let order = expand_links(view, &ranked, mask);
    let budget_chars = options.budget.max(1).saturating_mul(BYTES_PER_TOKEN);
    let header = format!(
        "# B-Plus 7D Vault Slice\nlayers: {layers} (0x{layers:02x}) budget: {}\n",
        options.budget
    );
    let mut text = header;
    let mut selected = Vec::new();
    let mut truncated = false;
    for index in order {
        let Some(node) = view.nodes.get(index) else {
            continue;
        };
        let block = render_node(node);
        if text.len() + block.len() > budget_chars && !selected.is_empty() {
            truncated = true;
            continue;
        }
        if selected.is_empty() && block.len() > budget_chars {
            let mut clipped = block;
            clipped.truncate(budget_chars.max(1));
            text.push_str(&clipped);
            selected.push(node.id.to_owned());
            truncated = true;
            break;
        }
        text.push('\n');
        text.push_str(&block);
        selected.push(node.id.to_owned());
    }
    let used_tokens = text.len().div_ceil(BYTES_PER_TOKEN);
    Slice {
        text,
        selected,
        used_tokens,
        truncated,
    }
}

pub fn query(vault: &crate::model::Vault, raw_query: &str, options: QueryOptions) -> Slice {
    let bytes = vault.to_bytes();
    match VaultRef::parse(&bytes) {
        Ok(view) => query_ref(&view, raw_query, options),
        Err(error) => Slice {
            text: format!("vault index error: {error}\n"),
            selected: Vec::new(),
            used_tokens: 0,
            truncated: false,
        },
    }
}
