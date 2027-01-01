use crate::model::{FORMAT_VERSION, Node, Vault};
use crate::store::{NodeRef, VaultRef};
use std::collections::BTreeMap;

impl Vault {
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
        VaultRef::parse_index_only(bytes).map(|view| view.to_owned())
    }

    pub fn with_ref_view<R>(&self, f: impl FnOnce(&VaultRef<'_>) -> R) -> R {
        let tags: Vec<String> = self
            .nodes
            .iter()
            .map(|node| node.tags.join("\u{1f}"))
            .collect();
        let nodes: Vec<NodeRef<'_>> = self
            .nodes
            .iter()
            .zip(tags.iter())
            .map(|(node, tags)| NodeRef {
                id: node.id.as_str(),
                layer: node.layer,
                title: node.title.as_str(),
                tags: tags.as_str(),
                body: node.body.as_str(),
                hits: node.hits,
                stamp: node.stamp,
                immutable: node.immutable,
            })
            .collect();
        let token_index: BTreeMap<&str, crate::bitplane::BitPlane> = self
            .token_index
            .iter()
            .map(|(token, plane)| (token.as_str(), plane.clone()))
            .collect();
        let owned_symbols = crate::symindex::build(&self.nodes);
        let symbol_index: BTreeMap<&str, Vec<crate::symindex::SymbolRef>> = owned_symbols
            .iter()
            .map(|(symbol, refs)| (symbol.as_str(), refs.clone()))
            .collect();
        let view = VaultRef {
            nodes,
            token_index,
            layer_index: self.layer_index.clone(),
            symbol_index,
        };
        f(&view)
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
    out.push(u8::from(node.immutable));
    out.extend_from_slice(&id[..usize::from(id_len)]);
    out.extend_from_slice(&title[..usize::from(title_len)]);
    out.extend_from_slice(&tags[..usize::from(tags_len)]);
    out.extend_from_slice(&body[..usize::try_from(body_len).unwrap_or(0)]);
}
