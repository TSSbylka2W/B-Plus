use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr, MirVRegInfo};
use crate::opt_egraph_core::{EGraph, ENode};
use bpc_parser::ast::UnaryOp;
use bpc_typecheck::Ty;
use std::collections::{HashMap, HashSet};

pub struct Emission {
    pub instrs: Vec<MirInstr>,
    pub extra: Vec<MirVRegInfo>,
}

fn node_cost(node: ENode, costs: &HashMap<usize, u64>) -> Option<u64> {
    let own = crate::opt_egraph_cost::node_latency(node);
    match node {
        ENode::Leaf(_) | ENode::Const(_) => Some(own),
        ENode::Not(child) => costs.get(&child).map(|cost| cost.saturating_add(own)),
        ENode::Bin(_, left, right) => {
            let a = costs.get(&left)?;
            let b = costs.get(&right)?;
            Some(a.saturating_add(*b).saturating_add(own))
        }
    }
}

fn cheapest_nodes_with(
    eg: &mut EGraph,
    allowed_leaf: &impl Fn(MirVReg) -> bool,
) -> (HashMap<usize, u64>, HashMap<usize, usize>) {
    let count = eg.count();
    let mut costs: HashMap<usize, u64> = HashMap::new();
    let mut best: HashMap<usize, usize> = HashMap::new();
    let rounds = count.clamp(1, 256);
    for _ in 0..rounds {
        let mut changed = false;
        for index in 0..count {
            let Some(node) = eg.canonical_node(index) else {
                continue;
            };
            if let ENode::Leaf(reg) = node
                && !allowed_leaf(reg)
            {
                continue;
            }
            let Some(cost) = node_cost(node, &costs) else {
                continue;
            };
            let root = eg.find(index);
            if costs.get(&root).is_none_or(|old| cost < *old) {
                costs.insert(root, cost);
                best.insert(root, index);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    (costs, best)
}

struct EmitState<'a> {
    eg: &'a mut EGraph,
    best: &'a HashMap<usize, usize>,
    memo: HashMap<usize, MirVReg>,
    base: usize,
    ty: Ty,
    instrs: Vec<MirInstr>,
    extra: Vec<MirVRegInfo>,
}

impl EmitState<'_> {
    fn temp(&mut self) -> MirVReg {
        let reg = MirVReg::new(self.base.saturating_add(self.extra.len()));
        self.extra.push(MirVRegInfo {
            ty: self.ty.clone(),
            unique: false,
            disjoint: false,
        });
        reg
    }

    fn ensure(
        &mut self,
        class: usize,
        dest: Option<MirVReg>,
        visiting: &mut HashSet<usize>,
    ) -> Option<MirVReg> {
        let root = self.eg.find(class);
        if let Some(&existing) = self.memo.get(&root) {
            if let Some(target) = dest
                && target != existing
            {
                self.instrs.push(MirInstr::Copy {
                    dest: target,
                    source: existing,
                });
                return Some(target);
            }
            return Some(existing);
        }
        if visiting.contains(&root) {
            return None;
        }
        let index = *self.best.get(&root)?;
        let node = self.eg.canonical_node(index)?;
        visiting.insert(root);
        let result = match node {
            ENode::Leaf(reg) => {
                let target = dest.unwrap_or(reg);
                if let Some(output) = dest
                    && output != reg
                {
                    self.instrs.push(MirInstr::Copy {
                        dest: output,
                        source: reg,
                    });
                }
                self.memo.insert(root, target);
                Some(target)
            }
            ENode::Const(value) => {
                let target = dest.unwrap_or_else(|| self.temp());
                self.instrs.push(MirInstr::Const {
                    dest: target,
                    value: MirConst::Int(value),
                });
                self.memo.insert(root, target);
                Some(target)
            }
            ENode::Not(child) => {
                let operand = self.ensure(child, None, visiting)?;
                let target = dest.unwrap_or_else(|| self.temp());
                self.instrs.push(MirInstr::Unary {
                    dest: target,
                    op: UnaryOp::BitNot,
                    operand,
                });
                self.memo.insert(root, target);
                Some(target)
            }
            ENode::Bin(op, left, right) => {
                let left_reg = self.ensure(left, None, visiting)?;
                let right_reg = self.ensure(right, None, visiting)?;
                let target = dest.unwrap_or_else(|| self.temp());
                self.instrs.push(MirInstr::Binary {
                    dest: target,
                    op,
                    left: left_reg,
                    right: right_reg,
                });
                self.memo.insert(root, target);
                Some(target)
            }
        };
        visiting.remove(&root);
        result
    }
}

pub fn extract_and_emit(
    eg: &mut EGraph,
    outputs: &[(MirVReg, usize)],
    base: usize,
    ty: Ty,
) -> Option<Emission> {
    extract_and_emit_available(eg, outputs, base, ty, &|_| true)
}

pub fn extract_and_emit_available(
    eg: &mut EGraph,
    outputs: &[(MirVReg, usize)],
    base: usize,
    ty: Ty,
    allowed_leaf: &impl Fn(MirVReg) -> bool,
) -> Option<Emission> {
    let (_, best) = cheapest_nodes_with(eg, allowed_leaf);
    let mut state = EmitState {
        eg,
        best: &best,
        memo: HashMap::new(),
        base,
        ty,
        instrs: Vec::new(),
        extra: Vec::new(),
    };
    for (dest, class) in outputs {
        let mut visiting = HashSet::new();
        state.ensure(*class, Some(*dest), &mut visiting)?;
    }
    Some(Emission {
        instrs: state.instrs,
        extra: state.extra,
    })
}
