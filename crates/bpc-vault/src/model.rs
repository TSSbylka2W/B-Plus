use crate::bitplane::BitPlane;
use crate::store::VaultRef;
use crate::text::node_tokens;
use std::collections::{BTreeMap, BTreeSet};

pub use crate::text::{extract_links, tokenize};

pub const MAX_NODES: usize = 1_500_000;
pub const FORMAT_VERSION: u32 = 5;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Node {
    pub id: String,
    pub layer: u8,
    pub title: String,
    pub tags: Vec<String>,
    pub body: String,
    pub hits: u32,
    pub stamp: u64,
}

impl Node {
    pub fn new(id: &str, layer: u8, title: &str, tags: &[&str], body: &str) -> Self {
        Self {
            id: id.to_owned(),
            layer: layer.clamp(1, 7),
            title: title.to_owned(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            body: body.trim().to_owned(),
            hits: 0,
            stamp: 0,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Vault {
    pub nodes: Vec<Node>,
    pub token_index: BTreeMap<String, BitPlane>,
    pub layer_index: [BitPlane; 7],
    ids: BTreeSet<String>,
}

impl Vault {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, node: Node) -> bool {
        if self.nodes.len() >= MAX_NODES || self.ids.contains(&node.id) {
            return false;
        }
        let index = self.nodes.len();
        let layer = usize::from(node.layer.clamp(1, 7) - 1);
        self.layer_index[layer].insert(index);
        for token in node_tokens(&node) {
            self.token_index.entry(token).or_default().insert(index);
        }
        self.ids.insert(node.id.clone());
        self.nodes.push(node);
        true
    }

    pub fn rebuild_index(&mut self) {
        self.token_index.clear();
        self.layer_index = std::array::from_fn(|_| BitPlane::empty());
        self.ids = self.nodes.iter().map(|node| node.id.clone()).collect();
        for (index, node) in self.nodes.iter().enumerate() {
            let layer = usize::from(node.layer.clamp(1, 7) - 1);
            self.layer_index[layer].insert(index);
            for token in node_tokens(node) {
                self.token_index.entry(token).or_default().insert(index);
            }
        }
    }

    pub fn update_node(&mut self, index: usize, node: Node) -> bool {
        let Some(slot) = self.nodes.get_mut(index) else {
            return false;
        };
        *slot = node;
        self.rebuild_index();
        true
    }

    pub fn remove_node(&mut self, index: usize) -> Option<Node> {
        if index >= self.nodes.len() {
            return None;
        }
        let removed = self.nodes.remove(index);
        self.ids.remove(&removed.id);
        self.rebuild_index();
        Some(removed)
    }

    pub fn replace_tail(&mut self, start: usize, nodes: Vec<Node>) -> bool {
        if start > self.nodes.len() || start.saturating_add(nodes.len()) > MAX_NODES {
            return false;
        }
        let mut seen: BTreeSet<&str> = self
            .nodes
            .iter()
            .take(start)
            .map(|node| node.id.as_str())
            .collect();
        for node in &nodes {
            if !seen.insert(node.id.as_str()) {
                return false;
            }
        }
        let ids: BTreeSet<String> = seen.into_iter().map(str::to_owned).collect();
        self.nodes.truncate(start);
        self.ids = ids;
        let mut keep = BitPlane::empty();
        for index in 0..start {
            keep.insert(index);
        }
        self.token_index.retain(|_, plane| {
            *plane = plane.intersect(&keep);
            plane.count() > 0
        });
        for plane in &mut self.layer_index {
            *plane = plane.intersect(&keep);
        }
        for node in nodes {
            let index = self.nodes.len();
            let layer = usize::from(node.layer.clamp(1, 7) - 1);
            self.layer_index[layer].insert(index);
            for token in node_tokens(&node) {
                self.token_index.entry(token).or_default().insert(index);
            }
            self.nodes.push(node);
        }
        true
    }

    pub fn replace_node(&mut self, index: usize, node: Node) -> bool {
        if index >= self.nodes.len()
            || (self.ids.contains(&node.id) && self.nodes.get(index).is_some_and(|old| old.id != node.id))
        {
            return false;
        }
        let old_tokens = node_tokens(&self.nodes[index]);
        let old_layer = usize::from(self.nodes[index].layer.clamp(1, 7) - 1);
        for token in &old_tokens {
            if let Some(plane) = self.token_index.get_mut(token) {
                plane.remove(index);
            }
        }
        self.layer_index[old_layer].remove(index);
        let layer = usize::from(node.layer.clamp(1, 7) - 1);
        self.layer_index[layer].insert(index);
        for token in node_tokens(&node) {
            self.token_index.entry(token).or_default().insert(index);
        }
        self.ids.remove(&self.nodes[index].id);
        self.ids.insert(node.id.clone());
        self.nodes[index] = node;
        self.token_index.retain(|_, plane| plane.count() > 0);
        true
    }

    pub fn move_tree_to_tail(&mut self) {
        let Some(first_tree) = self
            .nodes
            .iter()
            .position(|node| node.id.starts_with("tree-project-"))
        else {
            return;
        };
        let mixed = self
            .nodes
            .iter()
            .skip(first_tree)
            .any(|node| !node.id.starts_with("tree-project-"));
        if !mixed {
            return;
        }
        let (normal, tree): (Vec<Node>, Vec<Node>) = self
            .nodes
            .drain(..)
            .partition(|node| !node.id.starts_with("tree-project-"));
        self.nodes = normal;
        self.nodes.extend(tree);
        self.rebuild_index();
    }

    pub fn touch_nodes(&mut self, ids: &[String], stamp: u64) -> usize {
        let mut touched = 0_usize;
        for node in &mut self.nodes {
            if ids.iter().any(|id| id == &node.id) {
                node.hits = node.hits.saturating_add(1);
                if stamp > node.stamp {
                    node.stamp = stamp;
                }
                touched += 1;
            }
        }
        touched
    }

    pub fn layer_mask(&self, layers: u8) -> BitPlane {
        let mut mask = BitPlane::empty();
        for (index, plane) in self.layer_index.iter().enumerate() {
            if layers & (1_u8 << index) != 0 {
                mask.union_assign(plane);
            }
        }
        mask
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let plane_len = crate::bitplane::plane_bytes_for_nodes(self.nodes.len());
        out.extend_from_slice(b"BPV7");
        out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        out.extend_from_slice(&u32::try_from(plane_len).unwrap_or(u32::MAX).to_le_bytes());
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
            out.extend_from_slice(&plane.to_padded_bytes(plane_len));
        }
        for plane in &self.layer_index {
            out.extend_from_slice(&plane.to_padded_bytes(plane_len));
        }
        let symbols = crate::symindex::build(&self.nodes);
        out.extend_from_slice(
            &u32::try_from(symbols.len())
                .unwrap_or(u32::MAX)
                .to_le_bytes(),
        );
        for (symbol, refs) in &symbols {
            let raw = symbol.as_bytes();
            let len = u16::try_from(raw.len()).unwrap_or(u16::MAX);
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&raw[..usize::from(len)]);
            out.extend_from_slice(&u32::try_from(refs.len()).unwrap_or(u32::MAX).to_le_bytes());
            for item in refs {
                out.extend_from_slice(&item.node.to_le_bytes());
                out.extend_from_slice(&item.start.to_le_bytes());
                out.extend_from_slice(&item.end.to_le_bytes());
            }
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
    out.extend_from_slice(&node.hits.to_le_bytes());
    out.extend_from_slice(&node.stamp.to_le_bytes());
    out.extend_from_slice(&id[..usize::from(id_len)]);
    out.extend_from_slice(&title[..usize::from(title_len)]);
    out.extend_from_slice(&tags[..usize::from(tags_len)]);
    out.extend_from_slice(&body[..usize::try_from(body_len).unwrap_or(0)]);
}
