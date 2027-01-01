use crate::bitplane::BitPlane;
use crate::model::{Node, Vault, extract_links};
use crate::symindex::SymbolRef;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
pub struct NodeRef<'a> {
    pub id: &'a str,
    pub layer: u8,
    pub title: &'a str,
    pub tags: &'a str,
    pub body: &'a str,
    pub hits: u32,
    pub stamp: u64,
    pub immutable: bool,
}

pub struct VaultRef<'a> {
    pub nodes: Vec<NodeRef<'a>>,
    pub token_index: BTreeMap<&'a str, BitPlane>,
    pub layer_index: [BitPlane; 7],
    pub symbol_index: BTreeMap<&'a str, Vec<SymbolRef>>,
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

    fn u32_raw(&mut self) -> Option<u32> {
        let raw: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(u32::from_le_bytes(raw))
    }

    fn u64_raw(&mut self) -> Option<u64> {
        let raw: [u8; 8] = self.take(8)?.try_into().ok()?;
        Some(u64::from_le_bytes(raw))
    }

    fn text(&mut self, count: usize) -> Option<&'a str> {
        std::str::from_utf8(self.take(count)?).ok()
    }
}

fn parse_node<'a>(cursor: &mut Cursor<'a>, version: usize) -> Result<NodeRef<'a>, String> {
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
    let (hits, stamp, immutable) = if version >= 2 {
        let hits = cursor
            .u32_raw()
            .ok_or_else(|| "truncated node hits".to_owned())?;
        let stamp = cursor
            .u64_raw()
            .ok_or_else(|| "truncated node stamp".to_owned())?;
        let immutable = if version >= 6 {
            cursor
                .u8()
                .ok_or_else(|| "truncated node immutable".to_owned())?
                != 0
        } else {
            false
        };
        (hits, stamp, immutable)
    } else {
        (0, 0, false)
    };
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
    Ok(NodeRef {
        id,
        layer,
        title,
        tags,
        body,
        hits,
        stamp,
        immutable,
    })
}

fn parse_token_index<'a>(
    cursor: &mut Cursor<'a>,
    plane_len: usize,
) -> Result<BTreeMap<&'a str, BitPlane>, String> {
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
            .take(plane_len)
            .ok_or_else(|| "truncated bitplane".to_owned())?;
        let plane = BitPlane::from_bytes(raw).ok_or_else(|| "invalid bitplane".to_owned())?;
        token_index.insert(token, plane);
    }
    Ok(token_index)
}

fn parse_layer_index(cursor: &mut Cursor<'_>, plane_len: usize) -> Result<[BitPlane; 7], String> {
    let mut layer_index = std::array::from_fn(|_| BitPlane::empty());
    for plane in &mut layer_index {
        let raw = cursor
            .take(plane_len)
            .ok_or_else(|| "truncated layer plane".to_owned())?;
        *plane = BitPlane::from_bytes(raw).ok_or_else(|| "invalid layer plane".to_owned())?;
    }
    Ok(layer_index)
}

fn parse_symbol_index<'a>(
    cursor: &mut Cursor<'a>,
    version: usize,
) -> Result<BTreeMap<&'a str, Vec<SymbolRef>>, String> {
    let symbol_count = cursor
        .u32()
        .ok_or_else(|| "truncated symbol count".to_owned())?;
    let mut symbol_index = BTreeMap::new();
    for _ in 0..symbol_count {
        let len = cursor
            .u16()
            .ok_or_else(|| "truncated symbol length".to_owned())?;
        let symbol = cursor
            .text(len)
            .ok_or_else(|| "invalid symbol text".to_owned())?;
        let ref_count = cursor
            .u32()
            .ok_or_else(|| "truncated symbol ref count".to_owned())?;
        let mut refs = Vec::with_capacity(ref_count);
        for _ in 0..ref_count {
            let node = if version >= 5 {
                cursor
                    .u32()
                    .and_then(|value| u32::try_from(value).ok())
                    .ok_or_else(|| "truncated symbol node".to_owned())?
            } else {
                u32::try_from(
                    cursor
                        .u16()
                        .ok_or_else(|| "truncated symbol node".to_owned())?,
                )
                .unwrap_or(u32::MAX)
            };
            let start = cursor
                .u32_raw()
                .ok_or_else(|| "truncated symbol start".to_owned())?;
            let end = cursor
                .u32_raw()
                .ok_or_else(|| "truncated symbol end".to_owned())?;
            refs.push(SymbolRef { node, start, end });
        }
        symbol_index.insert(symbol, refs);
    }
    Ok(symbol_index)
}

impl<'a> VaultRef<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        Self::parse_inner(bytes, true)
    }

    pub fn parse_index_only(bytes: &'a [u8]) -> Result<Self, String> {
        Self::parse_inner(bytes, false)
    }

    fn parse_inner(bytes: &'a [u8], symbols: bool) -> Result<Self, String> {
        let mut cursor = Cursor { bytes, at: 0 };
        if cursor.take(4) != Some(b"BPV7".as_slice()) {
            return Err("vault index has an invalid magic header".to_owned());
        }
        let version = cursor
            .u32()
            .ok_or_else(|| "truncated vault header".to_owned())?;
        if !matches!(version, 1..=6) {
            return Err(format!("unsupported vault index version {version}"));
        }
        let plane_len = if version >= 5 {
            cursor
                .u32()
                .ok_or_else(|| "truncated bitplane length".to_owned())?
        } else if version >= 4 {
            64
        } else {
            32
        };
        let node_count = cursor
            .u32()
            .ok_or_else(|| "truncated node count".to_owned())?;
        let mut nodes = Vec::with_capacity(node_count);
        for _ in 0..node_count {
            nodes.push(parse_node(&mut cursor, version)?);
        }
        let token_index = parse_token_index(&mut cursor, plane_len)?;
        let layer_index = parse_layer_index(&mut cursor, plane_len)?;
        let symbol_index = if version >= 3 && symbols {
            parse_symbol_index(&mut cursor, version)?
        } else {
            BTreeMap::new()
        };
        Ok(Self {
            nodes,
            token_index,
            layer_index,
            symbol_index,
        })
    }

    pub fn to_owned(&self) -> Vault {
        let mut vault = Vault::new();
        for node in &self.nodes {
            let tags: Vec<String> = if node.tags.is_empty() {
                Vec::new()
            } else {
                node.tags.split('\u{1f}').map(str::to_owned).collect()
            };
            let layer = if node.layer == crate::root::ROOT_LAYER {
                node.layer
            } else {
                node.layer.clamp(1, 7)
            };
            let restored = Node {
                id: node.id.to_owned(),
                layer,
                title: node.title.to_owned(),
                tags,
                body: node.body.trim().to_owned(),
                hits: node.hits,
                stamp: node.stamp,
                immutable: node.immutable || layer == crate::root::ROOT_LAYER,
            };
            vault.ids.insert(restored.id.clone());
            vault.nodes.push(restored);
        }
        vault.token_index = self
            .token_index
            .iter()
            .map(|(token, plane)| ((*token).to_owned(), plane.clone()))
            .collect();
        vault.layer_index.clone_from(&self.layer_index);
        vault.ensure_root();
        vault
    }
}

pub fn node_ref_links(node: &NodeRef<'_>) -> Vec<String> {
    if node.id.starts_with("tree-project-") {
        return Vec::new();
    }
    extract_links(node.body)
}
