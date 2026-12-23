use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use crate::opt_loop::find_loops;
use crate::opt_prefetch_emit::insert_prefetch;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

pub const DISTANCE: u64 = 8;

pub struct LoopShape {
    pub nodes: Vec<usize>,
    pub index: MirVReg,
    pub end: MirVReg,
    pub strict: bool,
}

pub enum Access {
    Direct {
        base: MirVReg,
        scale: u32,
    },
    Indirect {
        index_base: MirVReg,
        index_scale: u32,
        index_ty: Ty,
        value_base: MirVReg,
        value_scale: u32,
    },
}

pub fn optimize_prefetch(function: &mut MirFunction) -> bool {
    if function.blocks.len() > 512 || function.vregs.len() > 4096 {
        return false;
    }
    let loops = find_loops(function);
    let mut changed = false;
    for item in loops {
        let Some(shape) = loop_shape(function, &item.nodes) else {
            continue;
        };
        if apply_loop(function, &shape) {
            changed = true;
        }
    }
    changed
}

fn loop_header(function: &MirFunction, nodes: &[usize]) -> Option<usize> {
    let dominators = crate::opt_dom::Dominators::compute(function);
    nodes.iter().copied().find(|candidate| {
        nodes
            .iter()
            .all(|other| dominators.dominates(*candidate, *other))
    })
}

fn loop_shape(function: &MirFunction, nodes: &[usize]) -> Option<LoopShape> {
    let header = loop_header(function, nodes)?;
    let block = function.blocks.get(header)?;
    let MirTerminator::Branch { condition, .. } = block.terminator.as_ref()? else {
        return None;
    };
    let defs = unique_defs(function);
    let compare = defs.get(condition)?;
    let MirInstr::Binary {
        op, left, right, ..
    } = compare
    else {
        return None;
    };
    let (index, end, strict) = ascending(*op, *left, *right)?;
    let is_i64 = |reg: MirVReg| {
        function
            .vregs
            .get(reg.index())
            .is_some_and(|info| info.ty == Ty::Int(IntKind::I64))
    };
    if !is_i64(index) || !is_i64(end) {
        return None;
    }
    if !increments_by_one(function, nodes, index, &defs) {
        return None;
    }
    Some(LoopShape {
        nodes: nodes.to_vec(),
        index,
        end,
        strict,
    })
}

fn ascending(op: BinaryOp, left: MirVReg, right: MirVReg) -> Option<(MirVReg, MirVReg, bool)> {
    match op {
        BinaryOp::Less => Some((left, right, true)),
        BinaryOp::LessEqual => Some((left, right, false)),
        _ => None,
    }
}

fn increments_by_one(
    function: &MirFunction,
    nodes: &[usize],
    index: MirVReg,
    defs: &HashMap<MirVReg, MirInstr>,
) -> bool {
    nodes.iter().any(|node| {
        let Some(block) = function.blocks.get(*node) else {
            return false;
        };
        block.instrs.iter().any(|instr| match instr {
            MirInstr::Binary {
                op: BinaryOp::Add,
                left,
                right,
                ..
            } => {
                if *left == index {
                    is_one(*right, defs)
                } else if *right == index {
                    is_one(*left, defs)
                } else {
                    false
                }
            }
            _ => false,
        })
    })
}

fn is_one(reg: MirVReg, defs: &HashMap<MirVReg, MirInstr>) -> bool {
    matches!(
        defs.get(&reg),
        Some(MirInstr::Const {
            value: crate::ir::MirConst::Int(1),
            ..
        })
    )
}

fn unique_defs(function: &MirFunction) -> HashMap<MirVReg, MirInstr> {
    let mut map = HashMap::new();
    let mut duplicate = Vec::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = defined_vreg(instr) {
                if let std::collections::hash_map::Entry::Vacant(slot) = map.entry(dest) {
                    slot.insert(instr.clone());
                } else {
                    duplicate.push(dest);
                }
            }
        }
    }
    for reg in duplicate {
        map.remove(&reg);
    }
    map
}

fn apply_loop(function: &mut MirFunction, shape: &LoopShape) -> bool {
    let defs = unique_defs(function);
    let mut direct = None;
    let mut indirect = None;
    for node in &shape.nodes {
        let Some(block) = function.blocks.get(*node) else {
            continue;
        };
        for (position, instr) in block.instrs.iter().enumerate() {
            let MirInstr::Load { address, .. } = instr else {
                continue;
            };
            match classify(*address, shape.index, &defs) {
                Some(access @ Access::Indirect { .. }) if indirect.is_none() => {
                    indirect = Some((*node, position, access));
                }
                Some(access) if direct.is_none() => {
                    direct = Some((*node, position, access));
                }
                _ => {}
            }
        }
    }
    let Some((block_index, position, access)) = indirect.or(direct) else {
        return false;
    };
    let Some(original) = function.blocks.get(block_index).cloned() else {
        return false;
    };
    insert_prefetch(function, block_index, position, &original, shape, access);
    true
}

fn classify(address: MirVReg, index: MirVReg, defs: &HashMap<MirVReg, MirInstr>) -> Option<Access> {
    let (base, idx, scale) = resolve_index(address, defs)?;
    if idx == index {
        return Some(Access::Direct { base, scale });
    }
    let Some(MirInstr::Load {
        address: index_address,
        ty: index_ty,
        ..
    }) = defs.get(&idx).cloned()
    else {
        return None;
    };
    let (index_base, index_idx, index_scale) = resolve_index(index_address, defs)?;
    if index_idx != index {
        return None;
    }
    Some(Access::Indirect {
        index_base,
        index_scale,
        index_ty,
        value_base: base,
        value_scale: scale,
    })
}

fn resolve_index(
    address: MirVReg,
    defs: &HashMap<MirVReg, MirInstr>,
) -> Option<(MirVReg, MirVReg, u32)> {
    match defs.get(&address)? {
        MirInstr::Index {
            base, index, scale, ..
        } => Some((*base, *index, *scale)),
        MirInstr::Offset { base, bytes: 0, .. } => resolve_index(*base, defs),
        _ => None,
    }
}
