use crate::bitplane::BitPlane;
use crate::model::{Node, Vault, extract_links};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
pub struct NodeRef<'a> {
    pub id: &'a str,
    pub layer: u8,
    pub title: &'a str,
    pub tags: &'a str,
    pub body: &'a str,
}

pub struct VaultRef<'a> {
    pub nodes: Vec<NodeRef<'a>>,
    pub token_index: BTreeMap<&'a str, BitPlane>,
    pub layer_index: [BitPlane; 7],
}

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(count)?;
        let slice = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(slice)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    fn u16(&mut self) -> Option<usize> {
        let raw: [u8; 2] = self.take(2)?.try_into().ok()?;
        Some(usize::from(u16::from_le_bytes(raw)))
    }

    fn u32(&mut self) -> Option<usize> {
        let raw: [u8; 4] = self.take(4)?.try_into().ok()?;
        usize::try_from(u32::from_le_bytes(raw)).ok()
    }

    fn text(&mut self, count: usize) -> Option<&'a str> {
        std::str::from_utf8(self.take(count)?).ok()
    }
}

impl<'a> VaultRef<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        let mut cursor = Cursor { bytes, at: 0 };
        if cursor.take(4) != Some(b"BPV7".as_slice()) {
            return Err("vault index has an invalid magic header".to_owned());
        }
        let version = cursor
            .u32()
            .ok_or_else(|| "truncated vault header".to_owned())?;
        if version != 1 {
            return Err(format!("unsupported vault index version {version}"));
        }
        let node_count = cursor
            .u32()
            .ok_or_else(|| "truncated node count".to_owned())?;
        let mut nodes = Vec::with_capacity(node_count);
        for _ in 0..node_count {
            let layer = cursor
                .u8()
                .ok_or_else(|| "truncated node layer".to_owned())?;
            let id_len = cursor
                .u16()
                .ok_or_else(|| "truncated id length".to_owned())?;
            let title_len = cursor
                .u16()
                .ok_or_else(|| "truncated title length".to_owned())?;
            let tags_len = cursor
                .u16()
                .ok_or_else(|| "truncated tags length".to_owned())?;
            let body_len = cursor
                .u32()
                .ok_or_else(|| "truncated body length".to_owned())?;
            let id = cursor
                .text(id_len)
                .ok_or_else(|| "invalid id text".to_owned())?;
            let title = cursor
                .text(title_len)
                .ok_or_else(|| "invalid title text".to_owned())?;
            let tags = cursor
                .text(tags_len)
                .ok_or_else(|| "invalid tags text".to_owned())?;
            let body = cursor
                .text(body_len)
                .ok_or_else(|| "invalid body text".to_owned())?;
            nodes.push(NodeRef {
                id,
                layer,
                title,
                tags,
                body,
            });
        }
        let token_count = cursor
            .u32()
            .ok_or_else(|| "truncated token count".to_owned())?;
        let mut token_index = BTreeMap::new();
        for _ in 0..token_count {
            let len = cursor
                .u16()
                .ok_or_else(|| "truncated token length".to_owned())?;
            let token = cursor
                .text(len)
                .ok_or_else(|| "invalid token text".to_owned())?;
            let raw = cursor
                .take(32)
                .ok_or_else(|| "truncated bitplane".to_owned())?;
            let plane = BitPlane::from_bytes(raw).ok_or_else(|| "invalid bitplane".to_owned())?;
            token_index.insert(token, plane);
        }
        let mut layer_index = [BitPlane::empty(); 7];
        for plane in &mut layer_index {
            let raw = cursor
                .take(32)
                .ok_or_else(|| "truncated layer plane".to_owned())?;
            *plane = BitPlane::from_bytes(raw).ok_or_else(|| "invalid layer plane".to_owned())?;
        }
        Ok(Self {
            nodes,
            token_index,
            layer_index,
        })
    }

    pub fn to_owned(&self) -> Vault {
        let mut vault = Vault::new();
        for node in &self.nodes {
            let tags: Vec<&str> = if node.tags.is_empty() {
                Vec::new()
            } else {
                node.tags.split('\u{1f}').collect()
            };
            let _ = vault.insert(Node::new(node.id, node.layer, node.title, &tags, node.body));
        }
        vault
    }
}

pub fn node_ref_links(node: &NodeRef<'_>) -> Vec<String> {
    extract_links(node.body)
}
