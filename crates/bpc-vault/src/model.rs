use crate::bitplane::BitPlane;
use crate::store::VaultRef;
use std::collections::BTreeMap;

pub const MAX_NODES: usize = 256;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Node {
    pub id: String,
    pub layer: u8,
    pub title: String,
    pub tags: Vec<String>,
    pub body: String,
}

impl Node {
    pub fn new(id: &str, layer: u8, title: &str, tags: &[&str], body: &str) -> Self {
        Self {
            id: id.to_owned(),
            layer: layer.clamp(1, 7),
            title: title.to_owned(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            body: body.trim().to_owned(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Vault {
    pub nodes: Vec<Node>,
    pub token_index: BTreeMap<String, BitPlane>,
    pub layer_index: [BitPlane; 7],
}

impl Vault {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, node: Node) -> bool {
        if self.nodes.len() >= MAX_NODES || self.nodes.iter().any(|item| item.id == node.id) {
            return false;
        }
        let index = self.nodes.len();
        let layer = usize::from(node.layer.clamp(1, 7) - 1);
        self.layer_index[layer].insert(index);
        for token in node_tokens(&node) {
            self.token_index.entry(token).or_default().insert(index);
        }
        self.nodes.push(node);
        true
    }

    pub fn layer_mask(&self, layers: u8) -> BitPlane {
        let mut mask = BitPlane::empty();
        for (index, plane) in self.layer_index.iter().enumerate() {
            if layers & (1_u8 << index) != 0 {
                mask.union_assign(*plane);
            }
        }
        mask
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"BPV7");
        out.extend_from_slice(&1_u32.to_le_bytes());
        out.extend_from_slice(
            &u32::try_from(self.nodes.len())
                .unwrap_or(u32::MAX)
                .to_le_bytes(),
        );
        for node in &self.nodes {
            write_node(&mut out, node);
        }
        out.extend_from_slice(
            &u32::try_from(self.token_index.len())
                .unwrap_or(u32::MAX)
                .to_le_bytes(),
        );
        for (token, plane) in &self.token_index {
            let raw = token.as_bytes();
            let len = u16::try_from(raw.len()).unwrap_or(u16::MAX);
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&raw[..usize::from(len)]);
            out.extend_from_slice(&plane.to_bytes());
        }
        for plane in self.layer_index {
            out.extend_from_slice(&plane.to_bytes());
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        VaultRef::parse(bytes).map(|view| view.to_owned())
    }
}

fn write_node(out: &mut Vec<u8>, node: &Node) {
    let id = node.id.as_bytes();
    let title = node.title.as_bytes();
    let tags = node.tags.join("\u{1f}");
    let tags = tags.as_bytes();
    let body = node.body.as_bytes();
    let id_len = u16::try_from(id.len()).unwrap_or(u16::MAX);
    let title_len = u16::try_from(title.len()).unwrap_or(u16::MAX);
    let tags_len = u16::try_from(tags.len()).unwrap_or(u16::MAX);
    let body_len = u32::try_from(body.len()).unwrap_or(u32::MAX);
    out.push(node.layer);
    out.extend_from_slice(&id_len.to_le_bytes());
    out.extend_from_slice(&title_len.to_le_bytes());
    out.extend_from_slice(&tags_len.to_le_bytes());
    out.extend_from_slice(&body_len.to_le_bytes());
    out.extend_from_slice(&id[..usize::from(id_len)]);
    out.extend_from_slice(&title[..usize::from(title_len)]);
    out.extend_from_slice(&tags[..usize::from(tags_len)]);
    out.extend_from_slice(&body[..usize::try_from(body_len).unwrap_or(0)]);
}

pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            current.push(ch.to_ascii_lowercase());
        } else if !current.is_empty() {
            if current.len() >= 2 {
                out.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        }
    }
    if current.len() >= 2 {
        out.push(current);
    }
    out.sort();
    out.dedup();
    out
}

pub fn node_tokens(node: &Node) -> Vec<String> {
    let mut text = String::new();
    text.push_str(&node.id);
    text.push(' ');
    text.push_str(&node.title);
    text.push(' ');
    for tag in &node.tags {
        text.push_str(tag);
        text.push(' ');
    }
    text.push_str(&node.body);
    tokenize(&text)
}

pub fn extract_links(body: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else {
            break;
        };
        let target = after[..end].trim();
        if !target.is_empty() {
            links.push(target.to_owned());
        }
        rest = &after[end + 2..];
    }
    links.sort();
    links.dedup();
    links
}
