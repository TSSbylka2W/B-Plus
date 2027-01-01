use crate::opt_twist_features::{FEATURE_DIM, extract, reachability, scaled, successors, to_f32};
use bpc_mir::{MirBlock, MirInstr, MirProgram, MirTerminator};
use bpc_parser::ast::BinaryOp;
use graph_ops::{def_of, is_memory, is_vector, uses_of};
use std::collections::HashMap;

mod graph_ops;

pub const NODE_DIM: usize = 10;
pub const EDGE_KINDS: usize = 3;
const MAX_NODES: usize = 96;
const MAX_EDGES: usize = 256;

#[derive(Clone, Debug)]
pub struct GraphNode {
    pub features: [f32; NODE_DIM],
    pub hot: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct GraphEdge {
    pub from: usize,
    pub to: usize,
    pub kind: usize,
    pub weight: f32,
}

#[derive(Clone, Debug)]
pub struct GraphFeatures {
    pub global: [f32; FEATURE_DIM],
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

fn loop_depths(reach: &[Vec<bool>], count: usize, blocks: &[MirBlock]) -> Vec<u32> {
    let mut depths = vec![0_u32; count];
    for (source, block) in blocks.iter().enumerate() {
        for target in successors(block) {
            if target >= count || target == source || !reach[target][source] {
                continue;
            }
            for block_index in 0..count {
                if reach[target][block_index]
                    && reach[block_index][source]
                    && let Some(slot) = depths.get_mut(block_index)
                {
                    *slot = slot.saturating_add(1);
                }
            }
        }
    }
    depths
}

fn block_features(block: &MirBlock, depth: u32, back_edges: usize) -> GraphNode {
    let mut total = 0_usize;
    let mut memory = 0_usize;
    let mut vectors = 0_usize;
    let mut bits = 0_usize;
    let mut calls = 0_usize;
    let mut refs = 0_usize;
    let mut uses = Vec::with_capacity(8);
    for instr in &block.instrs {
        total = total.saturating_add(1);
        if is_memory(instr) {
            memory = memory.saturating_add(1);
        }
        if is_vector(instr) {
            vectors = vectors.saturating_add(1);
        }
        if let MirInstr::Binary { op, .. } = instr
            && matches!(
                op,
                BinaryOp::BitAnd
                    | BinaryOp::BitOr
                    | BinaryOp::BitXor
                    | BinaryOp::ShiftLeft
                    | BinaryOp::ShiftRight
            )
        {
            bits = bits.saturating_add(1);
        }
        if matches!(instr, MirInstr::Call { .. }) {
            calls = calls.saturating_add(1);
        }
        uses.clear();
        uses_of(instr, &mut uses);
        let defined = usize::from(def_of(instr).is_some());
        refs = refs.saturating_add(uses.len()).saturating_add(defined);
    }
    let branch = usize::from(matches!(
        block.terminator,
        Some(MirTerminator::Branch { .. })
    ));
    let succ = successors(block).len();
    let depth_index = usize::try_from(depth).unwrap_or(0);
    let depth_f = to_f32(depth_index);
    let features = [
        scaled(total, 64),
        scaled(branch, 1),
        scaled(depth_index, 4),
        scaled(back_edges, 2),
        scaled(memory, 16),
        scaled(vectors, 16),
        scaled(bits, 16),
        scaled(calls, 4),
        scaled(refs, 64),
        scaled(succ, 2),
    ];
    let hot = scaled(vectors, 16).mul_add(
        3.0,
        scaled(total, 64).mul_add(2.0, depth_f.mul_add(4.0, 1.0)),
    );
    GraphNode { features, hot }
}

fn control_edges(
    blocks: &[MirBlock],
    reach: &[Vec<bool>],
    base: usize,
    budget: usize,
    back_edges: &mut [usize],
    edges: &mut Vec<GraphEdge>,
) {
    let count = blocks.len().min(budget);
    for (source, block) in blocks.iter().take(count).enumerate() {
        for target in successors(block) {
            if target >= count {
                continue;
            }
            let is_back = target != source && reach[target][source];
            if is_back && let Some(slot) = back_edges.get_mut(source) {
                *slot = slot.saturating_add(1);
            }
            if edges.len() >= MAX_EDGES {
                continue;
            }
            edges.push(GraphEdge {
                from: base + source,
                to: base + target,
                kind: usize::from(is_back),
                weight: if is_back { 1.5 } else { 1.0 },
            });
        }
    }
}

fn data_edges(blocks: &[MirBlock], budget: usize, base: usize, edges: &mut Vec<GraphEdge>) {
    let mut defs: HashMap<usize, usize> = HashMap::new();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut uses = Vec::with_capacity(8);
    for (block_index, block) in blocks.iter().take(budget).enumerate() {
        for instr in &block.instrs {
            uses.clear();
            uses_of(instr, &mut uses);
            for vreg in &uses {
                if let Some(&def_block) = defs.get(&vreg.index())
                    && def_block != block_index
                {
                    pairs.push((def_block, block_index));
                }
            }
            if let Some(dest) = def_of(instr) {
                defs.insert(dest.index(), block_index);
            }
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    for (from, to) in pairs {
        if edges.len() >= MAX_EDGES {
            break;
        }
        edges.push(GraphEdge {
            from: base + from,
            to: base + to,
            kind: 2,
            weight: 1.0,
        });
    }
}

pub fn extract_graph(program: &MirProgram) -> GraphFeatures {
    let global = extract(program);
    let reaches = reachability(program);
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for (function, reach) in program.functions.iter().zip(reaches.iter()) {
        if nodes.len() >= MAX_NODES {
            break;
        }
        let count = function.blocks.len();
        if count == 0 {
            continue;
        }
        let base = nodes.len();
        let budget = MAX_NODES.saturating_sub(base).min(count);
        let depths = loop_depths(reach, count, &function.blocks);
        let mut back_edges = vec![0_usize; count];
        control_edges(
            &function.blocks,
            reach,
            base,
            budget,
            &mut back_edges,
            &mut edges,
        );
        data_edges(&function.blocks, budget, base, &mut edges);
        for block_index in 0..budget {
            let Some(block) = function.blocks.get(block_index) else {
                continue;
            };
            let depth = depths.get(block_index).copied().unwrap_or(0);
            let back = back_edges.get(block_index).copied().unwrap_or(0);
            nodes.push(block_features(block, depth, back));
        }
    }
    GraphFeatures {
        global,
        nodes,
        edges,
    }
}

impl GraphFeatures {
    pub fn signature(&self) -> Vec<f32> {
        let mut out = self.global.to_vec();
        out.push(scaled(self.nodes.len(), MAX_NODES));
        out.push(scaled(self.edges.len(), MAX_EDGES));
        for node in self.nodes.iter().take(24) {
            out.extend_from_slice(&node.features);
            out.push(node.hot);
        }
        let mut kinds = [0_usize; EDGE_KINDS];
        for edge in &self.edges {
            if let Some(slot) = kinds.get_mut(edge.kind) {
                *slot = slot.saturating_add(1);
            }
        }
        for kind in kinds {
            out.push(scaled(kind, MAX_EDGES));
        }
        out
    }
}
