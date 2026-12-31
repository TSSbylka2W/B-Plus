use crate::bitplane::BitPlane;
use crate::root::{ROOT_LAYER, is_protected_node};
use crate::text::node_tokens;
use std::collections::{BTreeMap, BTreeSet};

pub use crate::text::{extract_links, tokenize};

pub const MAX_NODES: usize = 1_500_000;
pub const FORMAT_VERSION: u32 = 6;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Node {
    pub id: String,
    pub layer: u8,
    pub title: String,
    pub tags: Vec<String>,
    pub body: String,
    pub hits: u32,
    pub stamp: u64,
    pub immutable: bool,
}

impl Node {
    pub fn new(id: &str, layer: u8, title: &str, tags: &[&str], body: &str) -> Self {
        Self {
            id: id.to_owned(),
            layer: normalize_layer(layer),
            title: title.to_owned(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            body: body.trim().to_owned(),
            hits: 0,
            stamp: 0,
            immutable: false,
        }
    }
}

fn normalize_layer(layer: u8) -> u8 {
    if layer == ROOT_LAYER {
        ROOT_LAYER
    } else {
        layer.clamp(1, 7)
    }
}

fn layer_slot(layer: u8) -> Option<usize> {
    if layer == ROOT_LAYER {
        None
    } else {
        Some(usize::from(layer.clamp(1, 7) - 1))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Vault {
    pub nodes: Vec<Node>,
    pub token_index: BTreeMap<String, BitPlane>,
    pub layer_index: [BitPlane; 7],
    pub(crate) ids: BTreeSet<String>,
}

impl Vault {
    pub fn new() -> Self {
        Self::default()
    }

    fn index_single(&mut self, index: usize) {
        let Some(node) = self.nodes.get(index).cloned() else {
            return;
        };
        if let Some(slot) = layer_slot(node.layer) {
            self.layer_index[slot].insert(index);
        }
        for token in node_tokens(&node) {
            self.token_index.entry(token).or_default().insert(index);
        }
    }

    fn unindex_single(&mut self, index: usize) {
        let Some(node) = self.nodes.get(index).cloned() else {
            return;
        };
        if let Some(slot) = layer_slot(node.layer) {
            self.layer_index[slot].remove(index);
        }
        for token in node_tokens(&node) {
            if let Some(plane) = self.token_index.get_mut(&token) {
                plane.remove(index);
            }
        }
    }

    pub fn insert(&mut self, node: Node) -> bool {
        if self.nodes.len() >= MAX_NODES || self.ids.contains(&node.id) || is_protected_node(&node)
        {
            return false;
        }
        let index = self.nodes.len();
        if let Some(slot) = layer_slot(node.layer) {
            self.layer_index[slot].insert(index);
        }
        for token in node_tokens(&node) {
            self.token_index.entry(token).or_default().insert(index);
        }
        self.ids.insert(node.id.clone());
        self.nodes.push(node);
        true
    }

    pub(crate) fn insert_copy(&mut self, node: Node) {
        let index = self.nodes.len();
        if let Some(slot) = layer_slot(node.layer) {
            self.layer_index[slot].insert(index);
        }
        for token in node_tokens(&node) {
            self.token_index.entry(token).or_default().insert(index);
        }
        self.ids.insert(node.id.clone());
        self.nodes.push(node);
    }

    pub fn rebuild_index(&mut self) {
        self.token_index.clear();
        self.layer_index = std::array::from_fn(|_| BitPlane::empty());
        self.ids = self.nodes.iter().map(|node| node.id.clone()).collect();
        for index in 0..self.nodes.len() {
            self.index_single(index);
        }
    }

    pub fn update_node(&mut self, index: usize, node: Node) -> bool {
        if self.nodes.get(index).is_some_and(is_protected_node) || is_protected_node(&node) {
            return false;
        }
        let Some(slot) = self.nodes.get_mut(index) else {
            return false;
        };
        *slot = node;
        self.rebuild_index();
        true
    }

    pub fn remove_node(&mut self, index: usize) -> Option<Node> {
        if index >= self.nodes.len() || self.nodes.get(index).is_some_and(is_protected_node) {
            return None;
        }
        let removed = self.nodes.remove(index);
        self.ids.remove(&removed.id);
        self.rebuild_index();
        Some(removed)
    }

    fn protected_prefix(&self) -> usize {
        let mut count = 0_usize;
        while self.nodes.get(count).is_some_and(is_protected_node) {
            count = count.saturating_add(1);
        }
        count
    }

    pub fn replace_tail(&mut self, start: usize, nodes: Vec<Node>) -> bool {
        if start > self.nodes.len() || self.nodes.is_empty() {
            return false;
        }
        let start = start.max(self.protected_prefix());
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
            if is_protected_node(node) || !seen.insert(node.id.as_str()) {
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
            if let Some(slot) = layer_slot(node.layer) {
                self.layer_index[slot].insert(index);
            }
            for token in node_tokens(&node) {
                self.token_index.entry(token).or_default().insert(index);
            }
            self.nodes.push(node);
        }
        true
    }

    pub fn replace_node(&mut self, index: usize, node: Node) -> bool {
        if index >= self.nodes.len() || is_protected_node(&node) {
            return false;
        }
        if self.nodes.get(index).is_some_and(is_protected_node) {
            return false;
        }
        if self.ids.contains(&node.id)
            && self.nodes.get(index).is_some_and(|old| old.id != node.id)
        {
            return false;
        }
        self.unindex_single(index);
        self.ids.remove(
            self.nodes
                .get(index)
                .map_or("", |old| old.id.as_str()),
        );
        self.ids.insert(node.id.clone());
        if let Some(slot) = self.nodes.get_mut(index) {
            *slot = node;
        }
        self.index_single(index);
        self.token_index.retain(|_, plane| plane.count() > 0);
        true
    }

}
