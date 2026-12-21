use crate::opt_egraph_core::{EGraph, ENode};
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

pub const MAX_ITERS: usize = 4;
pub const MAX_APPLIES: usize = 256;

pub fn saturate(egraph: &mut EGraph) {
    let mut budget = MAX_APPLIES;
    for _ in 0..MAX_ITERS {
        let mut changed = false;
        let count = egraph.count();
        let consts = egraph.constant_map();
        let by_class = egraph.class_nodes();
        for index in 0..count {
            let Some(node) = egraph.canonical_node(index) else {
                continue;
            };
            let class = egraph.find(index);
            if apply_rules(egraph, class, node, &consts, &by_class, &mut budget) {
                changed = true;
            }
            if budget == 0 {
                break;
            }
        }
        if !changed || budget == 0 {
            break;
        }
    }
}

fn merge_const(egraph: &mut EGraph, class: usize, value: u64, budget: &mut usize) -> bool {
    let Some(constant) = egraph.add_node(ENode::Const(value)) else {
        return false;
    };
    egraph.merge(class, constant, budget)
}

fn apply_not(
    egraph: &mut EGraph,
    class: usize,
    child: usize,
    consts: &HashMap<usize, u64>,
    by_class: &HashMap<usize, Vec<ENode>>,
    budget: &mut usize,
) -> bool {
    let child_class = egraph.find(child);
    let mut changed = false;
    if let Some(value) = consts.get(&child_class).copied() {
        changed |= merge_const(egraph, class, !value, budget);
    }
    if let Some(nodes) = by_class.get(&child_class) {
        for item in nodes {
            if let ENode::Not(inner) = *item {
                changed |= egraph.merge(class, inner, budget);
            }
        }
    }
    changed
}

fn apply_subtract(
    egraph: &mut EGraph,
    class: usize,
    a: usize,
    b: usize,
    consts: &HashMap<usize, u64>,
    by_class: &HashMap<usize, Vec<ENode>>,
    budget: &mut usize,
) -> bool {
    let mut changed = false;
    if consts.get(&b).copied() == Some(0) {
        changed |= egraph.merge(class, a, budget);
    }
    if a == b {
        changed |= merge_const(egraph, class, 0, budget);
    }
    if let Some(nodes) = by_class.get(&a) {
        for item in nodes {
            if let ENode::Bin(BinaryOp::Add, x, y) = *item {
                let cx = egraph.find(x);
                let cy = egraph.find(y);
                if cx == b {
                    changed |= egraph.merge(class, cy, budget);
                } else if cy == b {
                    changed |= egraph.merge(class, cx, budget);
                }
            }
        }
    }
    changed
}

struct ApplyContext<'a> {
    consts: &'a HashMap<usize, u64>,
    by_class: &'a HashMap<usize, Vec<ENode>>,
    budget: &'a mut usize,
}

fn apply_binary(
    egraph: &mut EGraph,
    class: usize,
    op: BinaryOp,
    left: usize,
    right: usize,
    ctx: &mut ApplyContext<'_>,
) -> bool {
    let consts = ctx.consts;
    let by_class = ctx.by_class;
    let budget = &mut *ctx.budget;
    let a = egraph.find(left);
    let b = egraph.find(right);
    let va = consts.get(&a).copied();
    let vb = consts.get(&b).copied();
    let mut changed = false;
    if let (Some(x), Some(y)) = (va, vb)
        && let Some(value) = crate::opt_egraph_core::eval_bin(op, x, y)
    {
        changed |= merge_const(egraph, class, value, budget);
    }
    match op {
        BinaryOp::Add => {
            if vb == Some(0) {
                changed |= egraph.merge(class, a, budget);
            }
            if va == Some(0) {
                changed |= egraph.merge(class, b, budget);
            }
        }
        BinaryOp::Subtract => {
            changed |= apply_subtract(egraph, class, a, b, consts, by_class, budget);
        }
        BinaryOp::Multiply => {
            if va == Some(0) || vb == Some(0) {
                changed |= merge_const(egraph, class, 0, budget);
            } else if vb == Some(1) {
                changed |= egraph.merge(class, a, budget);
            } else if va == Some(1) {
                changed |= egraph.merge(class, b, budget);
            }
        }
        BinaryOp::BitAnd => {
            if a == b {
                changed |= egraph.merge(class, a, budget);
            }
            if va == Some(0) || vb == Some(0) {
                changed |= merge_const(egraph, class, 0, budget);
            } else if vb == Some(u64::MAX) {
                changed |= egraph.merge(class, a, budget);
            } else if va == Some(u64::MAX) {
                changed |= egraph.merge(class, b, budget);
            }
        }
        BinaryOp::BitOr => {
            if a == b {
                changed |= egraph.merge(class, a, budget);
            }
            if vb == Some(0) {
                changed |= egraph.merge(class, a, budget);
            }
            if va == Some(0) {
                changed |= egraph.merge(class, b, budget);
            }
        }
        BinaryOp::BitXor => {
            if a == b {
                changed |= merge_const(egraph, class, 0, budget);
            }
            if vb == Some(0) {
                changed |= egraph.merge(class, a, budget);
            }
            if va == Some(0) {
                changed |= egraph.merge(class, b, budget);
            }
        }
        _ => {}
    }
    changed
}

pub fn apply_rules(
    egraph: &mut EGraph,
    class: usize,
    node: ENode,
    consts: &HashMap<usize, u64>,
    by_class: &HashMap<usize, Vec<ENode>>,
    budget: &mut usize,
) -> bool {
    match node {
        ENode::Not(child) => apply_not(egraph, class, child, consts, by_class, budget),
        ENode::Bin(op, left, right) => {
            let mut ctx = ApplyContext {
                consts,
                by_class,
                budget,
            };
            apply_binary(egraph, class, op, left, right, &mut ctx)
        }
        ENode::Leaf(_) | ENode::Const(_) => false,
    }
}
