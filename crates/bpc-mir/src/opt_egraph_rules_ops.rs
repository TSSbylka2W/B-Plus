use crate::opt_egraph_core::{EGraph, ENode};
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

pub fn merge_shift(
    egraph: &mut EGraph,
    class: usize,
    operand: usize,
    amount: u64,
    budget: &mut usize,
) -> bool {
    let Some(shift) = egraph.add_node(ENode::Const(amount)) else {
        return false;
    };
    let Some(shifted) = egraph.add_node(ENode::Bin(BinaryOp::ShiftLeft, operand, shift)) else {
        return false;
    };
    egraph.merge(class, shifted, budget)
}

pub fn apply_absorption(
    egraph: &mut EGraph,
    class: usize,
    a: usize,
    b: usize,
    inner: BinaryOp,
    by_class: &HashMap<usize, Vec<ENode>>,
    budget: &mut usize,
) -> bool {
    let Some(nodes) = by_class.get(&a) else {
        return false;
    };
    let mut changed = false;
    for item in nodes {
        if let ENode::Bin(op, x, y) = *item
            && op == inner
            && (egraph.find(x) == b || egraph.find(y) == b)
        {
            changed |= egraph.merge(class, b, budget);
        }
    }
    changed
}

pub fn apply_multiply(
    egraph: &mut EGraph,
    class: usize,
    operands: (usize, usize),
    values: (Option<u64>, Option<u64>),
    budget: &mut usize,
    merge_const: &mut impl FnMut(&mut EGraph, usize, u64, &mut usize) -> bool,
) -> bool {
    let (a, b) = operands;
    let (va, vb) = values;
    let mut changed = false;
    if va == Some(0) || vb == Some(0) {
        changed |= merge_const(egraph, class, 0, budget);
    } else if vb == Some(1) {
        changed |= egraph.merge(class, a, budget);
    } else if va == Some(1) {
        changed |= egraph.merge(class, b, budget);
    } else {
        if let Some(amount) = vb.filter(|value| *value != 0 && value.is_power_of_two()) {
            changed |= merge_shift(egraph, class, a, u64::from(amount.trailing_zeros()), budget);
        }
        if let Some(amount) = va.filter(|value| *value != 0 && value.is_power_of_two()) {
            changed |= merge_shift(egraph, class, b, u64::from(amount.trailing_zeros()), budget);
        }
    }
    changed
}
