use crate::ids::MirVReg;
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

const MAX_NODES: usize = 2500;
const MAX_CLASSES: usize = 2500;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ENode {
    Leaf(MirVReg),
    Const(u64),
    Not(usize),
    Bin(BinaryOp, usize, usize),
}

pub struct EGraph {
    nodes: Vec<ENode>,
    parent: Vec<usize>,
    hashcons: HashMap<ENode, usize>,
}

impl EGraph {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            parent: Vec::new(),
            hashcons: HashMap::new(),
        }
    }

    pub fn find(&mut self, index: usize) -> usize {
        let mut current = index;
        for _ in 0..self.parent.len().max(1) {
            let Some(&parent) = self.parent.get(current) else {
                return current;
            };
            if parent == current {
                return current;
            }
            let next = self.find_root(parent);
            if let Some(slot) = self.parent.get_mut(current) {
                *slot = next;
            }
            current = next;
        }
        current
    }

    fn find_root(&self, mut index: usize) -> usize {
        for _ in 0..self.parent.len().max(1) {
            let Some(&parent) = self.parent.get(index) else {
                return index;
            };
            if parent == index {
                return index;
            }
            index = parent;
        }
        index
    }

    pub fn canon(&mut self, node: ENode) -> ENode {
        match node {
            ENode::Leaf(reg) => ENode::Leaf(reg),
            ENode::Const(value) => ENode::Const(value),
            ENode::Not(child) => ENode::Not(self.find(child)),
            ENode::Bin(op, left, right) => ENode::Bin(op, self.find(left), self.find(right)),
        }
    }

    pub fn rebuild_hashcons(&mut self) {
        let nodes = self.nodes.clone();
        self.hashcons.clear();
        for (index, node) in nodes.iter().enumerate() {
            let key = self.canon(*node);
            let root = self.find(index);
            self.hashcons.entry(key).or_insert(root);
        }
    }

    pub fn add_node(&mut self, node: ENode) -> Option<usize> {
        let key = self.canon(node);
        if let Some(&existing) = self.hashcons.get(&key) {
            return Some(self.find(existing));
        }
        if self.nodes.len() >= MAX_NODES || self.parent.len() >= MAX_CLASSES {
            return None;
        }
        let index = self.nodes.len();
        self.nodes.push(key);
        self.parent.push(index);
        self.hashcons.insert(key, index);
        Some(index)
    }

    pub fn merge(&mut self, left: usize, right: usize, budget: &mut usize) -> bool {
        if *budget == 0 {
            return false;
        }
        let left_root = self.find(left);
        let right_root = self.find(right);
        if left_root == right_root {
            return false;
        }
        let Some(slot) = self.parent.get_mut(right_root) else {
            return false;
        };
        *slot = left_root;
        *budget = budget.saturating_sub(1);
        self.rebuild_hashcons();
        true
    }

    pub fn count(&self) -> usize {
        self.nodes.len()
    }

    pub fn node(&self, index: usize) -> Option<ENode> {
        self.nodes.get(index).copied()
    }

    pub fn canonical_node(&mut self, index: usize) -> Option<ENode> {
        let node = self.node(index)?;
        Some(self.canon(node))
    }

    pub fn constant_map(&mut self) -> HashMap<usize, u64> {
        let count = self.nodes.len();
        let mut values = HashMap::new();
        for index in 0..count {
            let Some(ENode::Const(value)) = self.canonical_node(index) else {
                continue;
            };
            let root = self.find(index);
            values.entry(root).or_insert(value);
        }
        values
    }

    pub fn class_nodes(&mut self) -> HashMap<usize, Vec<ENode>> {
        let count = self.nodes.len();
        let mut result: HashMap<usize, Vec<ENode>> = HashMap::new();
        for index in 0..count {
            let Some(node) = self.canonical_node(index) else {
                continue;
            };
            let root = self.find(index);
            result.entry(root).or_default().push(node);
        }
        result
    }
}

pub fn eval_bin(op: BinaryOp, left: u64, right: u64) -> Option<u64> {
    match op {
        BinaryOp::Add => Some(left.wrapping_add(right)),
        BinaryOp::Subtract => Some(left.wrapping_sub(right)),
        BinaryOp::Multiply => Some(left.wrapping_mul(right)),
        BinaryOp::ShiftLeft => Some(left.wrapping_shl((right & 63) as u32)),
        BinaryOp::BitAnd => Some(left & right),
        BinaryOp::BitOr => Some(left | right),
        BinaryOp::BitXor => Some(left ^ right),
        _ => None,
    }
}

pub fn op_eligible(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Remainder
            | BinaryOp::ShiftLeft
            | BinaryOp::ShiftRight
            | BinaryOp::BitAnd
            | BinaryOp::BitOr
            | BinaryOp::BitXor
    )
}
