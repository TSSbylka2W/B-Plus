use super::{HarvestEntry, KIND_FUNCTION, MAGIC};
use crate::opt_twist_features::FEATURE_DIM;
use crate::opt_twist_graph::{EDGE_KINDS, GraphEdge, GraphFeatures, GraphNode, NODE_DIM};

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }

    fn u32(&mut self) -> Option<u32> {
        let raw: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(u32::from_le_bytes(raw))
    }

    fn u64(&mut self) -> Option<u64> {
        let raw: [u8; 8] = self.take(8)?.try_into().ok()?;
        Some(u64::from_le_bytes(raw))
    }

    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.u32()?))
    }

    fn string(&mut self) -> Option<String> {
        let len = usize::try_from(self.u32()?).ok()?;
        let slice = self.take(len)?;
        String::from_utf8(slice.to_vec()).ok()
    }
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_f32(out: &mut Vec<u8>, value: f32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_string(out: &mut Vec<u8>, text: &str) {
    let len = u32::try_from(text.len()).unwrap_or(0);
    push_u32(out, len);
    let bytes = text.as_bytes();
    let take = usize::try_from(len).unwrap_or(0).min(bytes.len());
    if let Some(slice) = bytes.get(..take) {
        out.extend_from_slice(slice);
    }
}

fn encode_graph(out: &mut Vec<u8>, graph: &GraphFeatures) {
    for value in graph.global.iter().take(FEATURE_DIM) {
        push_f32(out, *value);
    }
    push_u32(out, u32::try_from(graph.nodes.len()).unwrap_or(0));
    for node in &graph.nodes {
        for value in node.features.iter().take(NODE_DIM) {
            push_f32(out, *value);
        }
        push_f32(out, node.hot);
    }
    push_u32(out, u32::try_from(graph.edges.len()).unwrap_or(0));
    for edge in &graph.edges {
        push_u32(out, u32::try_from(edge.from).unwrap_or(0));
        push_u32(out, u32::try_from(edge.to).unwrap_or(0));
        push_u32(out, u32::try_from(edge.kind).unwrap_or(0));
        push_f32(out, edge.weight);
    }
}

fn decode_graph(reader: &mut Reader<'_>) -> Option<GraphFeatures> {
    let mut global = [0.0_f32; FEATURE_DIM];
    for slot in &mut global {
        *slot = reader.f32()?;
    }
    let node_count = usize::try_from(reader.u32()?).ok()?.min(64);
    let mut nodes = Vec::with_capacity(node_count);
    for _ in 0..node_count {
        let mut features = [0.0_f32; NODE_DIM];
        for slot in &mut features {
            *slot = reader.f32()?;
        }
        let hot = reader.f32()?;
        nodes.push(GraphNode { features, hot });
    }
    let edge_count = usize::try_from(reader.u32()?).ok()?.min(256);
    let mut edges = Vec::with_capacity(edge_count);
    for _ in 0..edge_count {
        let from = usize::try_from(reader.u32()?).ok()?;
        let to = usize::try_from(reader.u32()?).ok()?;
        let kind = usize::try_from(reader.u32()?).ok()?.min(EDGE_KINDS);
        let weight = reader.f32()?;
        edges.push(GraphEdge {
            from,
            to,
            kind,
            weight,
        });
    }
    Some(GraphFeatures {
        global,
        nodes,
        edges,
    })
}

fn encode_entry(out: &mut Vec<u8>, entry: &HarvestEntry) {
    push_u64(out, entry.key);
    push_string(out, &entry.name);
    push_u32(out, u32::from(entry.kind));
    push_u64(out, entry.hits);
    push_f32(out, entry.value);
    push_u32(out, u32::try_from(entry.archetype).unwrap_or(0));
    push_u32(out, u32::try_from(entry.difficulty).unwrap_or(0));
    push_u64(out, entry.seed);
    push_string(out, &entry.source);
    encode_graph(out, &entry.graph);
}

fn decode_entry(reader: &mut Reader<'_>) -> Option<HarvestEntry> {
    let key = reader.u64()?;
    let name = reader.string()?;
    let kind = u8::try_from(reader.u32()?).unwrap_or(KIND_FUNCTION);
    let hits = reader.u64()?;
    let value = reader.f32()?;
    let archetype = usize::try_from(reader.u32()?).ok()?;
    let difficulty = usize::try_from(reader.u32()?).ok()?;
    let seed = reader.u64()?;
    let source = reader.string()?;
    let graph = decode_graph(reader)?;
    Some(HarvestEntry {
        key,
        name,
        kind,
        hits,
        value,
        archetype,
        difficulty,
        seed,
        source,
        graph,
    })
}

pub(super) fn read_entries(data: &[u8]) -> Vec<HarvestEntry> {
    let mut entries = Vec::new();
    if data.get(0..4) != Some(MAGIC.as_slice()) {
        return entries;
    }
    let mut reader = Reader::new(data);
    reader.pos = 4;
    let Some(count) = reader.u32() else {
        return entries;
    };
    for _ in 0..count {
        let Some(entry) = decode_entry(&mut reader) else {
            break;
        };
        entries.push(entry);
    }
    entries
}

pub(super) fn write_entries(entries: &[HarvestEntry]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&MAGIC);
    push_u32(&mut out, u32::try_from(entries.len()).unwrap_or(0));
    for entry in entries {
        encode_entry(&mut out, entry);
    }
    out
}
