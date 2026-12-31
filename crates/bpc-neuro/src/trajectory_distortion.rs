use crate::semantic_topology::{Distortion, SemanticState};
use bpc_vault::{
    LIFE_LAYER, LIFE_TITLE, Node, build_vault, default_index_path, load_index, write_index_file,
};
use std::path::Path;

const DISTORTION_NODE_ID: &str = "mem-life-anastasia-distortion";
const DISTORTION_TAG: &str = "anastasia_distortion";

fn hex_encode(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(text.len().saturating_mul(2));
    for byte in text.bytes() {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let Some(symbol) = HEX.get(high) {
            out.push(char::from(*symbol));
        }
        if let Some(symbol) = HEX.get(low) {
            out.push(char::from(*symbol));
        }
    }
    out
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn hex_decode(text: &str) -> Option<String> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let high = hex_nibble(pair[0])?;
        let low = hex_nibble(pair[1])?;
        out.push((high << 4) | low);
    }
    String::from_utf8(out).ok()
}

fn encode_record(milli: i32, record: &Distortion) -> String {
    format!(
        "{milli}:{}:{}:{}",
        hex_encode(&record.source),
        hex_encode(&record.claim),
        hex_encode(&record.reality)
    )
}

pub fn encode_distortion(semantic: &SemanticState) -> String {
    format!("{}:::", semantic.distortion_milli)
}

pub fn decode_distortion(text: &str) -> Option<(i32, Option<Distortion>)> {
    let mut parts = text.split(':');
    let milli = parts.next()?.parse::<i32>().ok()?;
    let source = hex_decode(parts.next()?)?;
    let claim = hex_decode(parts.next()?)?;
    let reality = hex_decode(parts.next()?)?;
    let record = if milli > 0 && !source.is_empty() && !claim.is_empty() && !reality.is_empty() {
        Some(Distortion {
            source,
            claim,
            reality,
            severity_milli: milli,
        })
    } else {
        None
    };
    Some((milli.max(0), record))
}

fn vault_for(root: &Path) -> bpc_vault::Vault {
    load_index(root).unwrap_or_else(|_| build_vault(root))
}

pub fn save_distortion_state(root: &Path, semantic: &SemanticState) -> Result<(), String> {
    let mut vault = vault_for(root);
    let existing = vault
        .nodes
        .iter()
        .position(|node| node.id == DISTORTION_NODE_ID);
    let record = if semantic.distortion_milli > 0 {
        semantic.distortion.as_ref()
    } else {
        None
    };
    if let Some(record) = record {
        let body = encode_record(semantic.distortion_milli, record);
        let mut node = Node::new(
            DISTORTION_NODE_ID,
            LIFE_LAYER,
            LIFE_TITLE,
            &["memory", "life", "episodic", DISTORTION_TAG],
            &body,
        );
        node.stamp = bpc_vault::unix_now();
        if let Some(index) = existing {
            vault.nodes[index] = node;
        } else if !vault.insert(node) {
            return Err("cannot store distortion state".to_owned());
        }
    } else if existing.is_some() {
        vault.nodes.retain(|node| node.id != DISTORTION_NODE_ID);
    } else {
        return Ok(());
    }
    vault.rebuild_index();
    write_index_file(&default_index_path(root), &vault.to_bytes())
}

pub fn load_distortion_state(root: &Path, milli: i32) -> Option<Distortion> {
    if milli <= 0 {
        return None;
    }
    let vault = vault_for(root);
    let node = vault
        .nodes
        .iter()
        .find(|node| node.id == DISTORTION_NODE_ID)?;
    let (_, record) = decode_distortion(&node.body)?;
    let mut record = record?;
    record.severity_milli = milli;
    Some(record)
}
