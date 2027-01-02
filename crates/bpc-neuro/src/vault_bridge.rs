use crate::gpu_snn_types::{AXES, WORDS_PER_AXIS};
use crate::vault_bridge_extra::{neighbor_lines, typed_examples};
use crate::verify_pool_types::CodeLanguage;
use crate::{NeuroError, Result};
use bpc_vault::{Node, Vault, default_index_path, load_index};
use std::fs;
use std::path::Path;

pub const VAULT_LAYERS: usize = 7;
pub const SLICE_LINE_LIMIT: usize = 24;
pub const SLICE_CHAR_LIMIT: usize = 1600;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct VaultSlice {
    pub signatures: Vec<String>,
    pub rules: Vec<String>,
    pub imports: Vec<String>,
    pub patterns: Vec<String>,
    pub examples: Vec<String>,
    pub neighbors: Vec<String>,
    pub context: String,
    pub axes: [[u32; WORDS_PER_AXIS]; AXES],
    pub selected_nodes: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct VaultUpdate {
    pub applied: bool,
    pub inserted: usize,
    pub nodes: usize,
    pub path: String,
}

pub fn layer_axis(layer: u8) -> usize {
    usize::from(layer.clamp(1, 7) - 1).min(AXES - 1)
}

fn fnv_word(seed: u32, bytes: &[u8]) -> u32 {
    let mut hash = 0x811C_9DC5_u32 ^ seed;
    for byte in bytes {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

fn clip(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_owned()
}

fn node_relevant(node: &Node, query: &str, target: &str) -> usize {
    let haystack = format!("{} {} {}", node.id, node.title, node.body).to_ascii_lowercase();
    let mut score = 0_usize;
    for token in query
        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .chain(target.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_'))
    {
        if token.len() >= 3 && haystack.contains(&token.to_ascii_lowercase()) {
            score = score.saturating_add(1);
        }
    }
    score
}

fn layer_lines(vault: &Vault, axis: usize, query: &str, target: &str, limit: usize) -> Vec<String> {
    let mut ranked: Vec<(usize, usize, String)> = vault
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| layer_axis(node.layer) == axis)
        .map(|(index, node)| {
            let score = node_relevant(node, query, target);
            let line = format!("{}: {}", node.title, clip(&first_line(&node.body), 96));
            (score, index, line)
        })
        .collect();
    ranked.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, _, line)| line)
        .collect()
}

fn compose_context(slice: &VaultSlice) -> String {
    let mut lines = Vec::new();
    for item in &slice.signatures {
        lines.push(format!("L1 {item}"));
    }
    for item in &slice.rules {
        lines.push(format!("L2 {item}"));
    }
    for item in &slice.imports {
        lines.push(format!("L3 {item}"));
    }
    for item in &slice.patterns {
        lines.push(format!("L6 {item}"));
    }
    for item in &slice.examples {
        lines.push(format!("EX {item}"));
    }
    for item in &slice.neighbors {
        lines.push(format!("L4 {item}"));
    }
    let mut text = String::new();
    for line in lines {
        let clipped = clip(&line, 120);
        if text
            .chars()
            .count()
            .saturating_add(clipped.chars().count() + 1)
            > SLICE_CHAR_LIMIT
        {
            break;
        }
        text.push_str(&clipped);
        text.push('\n');
    }
    text
}

fn encode_axes(slice: &VaultSlice) -> [[u32; WORDS_PER_AXIS]; AXES] {
    let sigs = slice.signatures.join("\n");
    let rules = slice.rules.join("\n");
    let imports = slice.imports.join("\n");
    let patterns = slice.patterns.join("\n");
    let neighbors = slice.neighbors.join("\n");
    let layers: [&[u8]; AXES] = [
        slice.context.as_bytes(),
        sigs.as_bytes(),
        rules.as_bytes(),
        imports.as_bytes(),
        patterns.as_bytes(),
        neighbors.as_bytes(),
        slice.context.as_bytes(),
    ];
    let mut axes = [[0_u32; WORDS_PER_AXIS]; AXES];
    for (axis, row) in axes.iter_mut().enumerate() {
        let source = layers.get(axis).copied().unwrap_or(&[]);
        for (word, cell) in row.iter_mut().enumerate() {
            let seed = u32::try_from(axis.saturating_mul(31).saturating_add(word)).unwrap_or(0);
            *cell = fnv_word(seed, source);
        }
    }
    axes
}

pub fn collect_slice(vault: &Vault, target: &str, query: &str) -> VaultSlice {
    let per_layer = SLICE_LINE_LIMIT / 4;
    let mut slice = VaultSlice {
        signatures: layer_lines(vault, 0, query, target, per_layer),
        rules: layer_lines(vault, 1, query, target, per_layer),
        imports: layer_lines(vault, 2, query, target, per_layer),
        patterns: layer_lines(vault, 5, query, target, per_layer),
        examples: typed_examples(vault, query, 5),
        neighbors: neighbor_lines(vault, target, per_layer),
        ..VaultSlice::default()
    };
    slice.selected_nodes = slice
        .signatures
        .len()
        .saturating_add(slice.rules.len())
        .saturating_add(slice.imports.len())
        .saturating_add(slice.patterns.len())
        .saturating_add(slice.examples.len())
        .saturating_add(slice.neighbors.len());
    slice.context = compose_context(&slice);
    slice.axes = encode_axes(&slice);
    slice
}

fn extract_lines(source: &str, predicates: &[&str], limit: usize) -> Vec<String> {
    source
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && predicates.iter().any(|prefix| line.contains(prefix)))
        .take(limit)
        .map(|line| clip(line, 110))
        .collect()
}

fn sanitize_id(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(48).collect()
}

fn save_vault(root: &Path, vault: &Vault) -> Result<String> {
    let path = default_index_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| NeuroError::Io(format!("cannot create vault dir: {error}")))?;
    }
    fs::write(&path, vault.to_bytes())
        .map_err(|error| NeuroError::Io(format!("cannot write vault index: {error}")))?;
    Ok(path.to_string_lossy().into_owned())
}

pub fn update_after_reward(
    root: &Path,
    target_file: &str,
    language: CodeLanguage,
    source: &str,
    reward_milli: i32,
) -> Result<VaultUpdate> {
    if reward_milli < crate::verify_pool_types::REWARD_SUCCESS_MILLI {
        return Ok(VaultUpdate::default());
    }
    let trace = crate::neuro_agent_origin::bench_trace();
    let phase = std::time::Instant::now();
    let mut vault = load_index(root).unwrap_or_else(|_| bpc_vault::build_vault(root));
    let load_ms = phase.elapsed().as_millis();
    let mutate_start = std::time::Instant::now();
    let stamp = sanitize_id(target_file);
    let language_tag = language.label();
    let signatures = extract_lines(
        source,
        &[
            "fn ", "struct ", "enum ", "trait ", "type ", "const ", "pub ",
        ],
        8,
    );
    let imports = extract_lines(source, &["use ", "mod ", "import ", "extern "], 8);
    let mut inserted = 0_usize;
    if !signatures.is_empty() {
        let id = format!("mem-neuro-sig-{stamp}");
        let body = signatures.join("\n");
        if vault.insert(Node::new(
            &id,
            1,
            &format!("{target_file} signatures"),
            &["neuro", "signature", language_tag],
            &body,
        )) {
            inserted = inserted.saturating_add(1);
        }
    }
    if !imports.is_empty() {
        let id = format!("mem-neuro-imp-{stamp}");
        let body = imports.join("\n");
        if vault.insert(Node::new(
            &id,
            3,
            &format!("{target_file} imports"),
            &["neuro", "imports", language_tag],
            &body,
        )) {
            inserted = inserted.saturating_add(1);
        }
    }
    let pattern_id = format!("mem-neuro-pat-{stamp}");
    let pattern_body = clip(source, 600);
    if vault.insert(Node::new(
        &pattern_id,
        6,
        &format!("{target_file} verified pattern"),
        &["neuro", "pattern", language_tag],
        &pattern_body,
    )) {
        inserted = inserted.saturating_add(1);
    }
    if inserted == 0 {
        let path = default_index_path(root).to_string_lossy().into_owned();
        return Ok(VaultUpdate {
            applied: false,
            inserted: 0,
            nodes: vault.nodes.len(),
            path,
        });
    }
    let mutate_ms = mutate_start.elapsed().as_millis();
    let save_start = std::time::Instant::now();
    let path = save_vault(root, &vault)?;
    if trace {
        eprintln!(
            "timing vault load_ms={} mutate_ms={} save_ms={} nodes={}",
            load_ms,
            mutate_ms,
            save_start.elapsed().as_millis(),
            vault.nodes.len()
        );
    }
    Ok(VaultUpdate {
        applied: true,
        inserted,
        nodes: vault.nodes.len(),
        path,
    })
}

pub fn vault_slice_for(root: &Path, target: &str, query: &str) -> VaultSlice {
    let vault = bpc_vault::vault_shared_for(root);
    collect_slice(&vault, target, query)
}

#[cfg(test)]
#[path = "vault_bridge_tests.rs"]
mod tests;
