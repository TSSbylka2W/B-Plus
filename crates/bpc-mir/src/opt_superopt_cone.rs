use crate::ids::MirVReg;
use crate::ir::{MirBlock, MirFunction, MirInstr};
use crate::opt_sat::op_supported;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{IntKind, Ty};
use std::collections::{BTreeSet, HashMap, HashSet};

const MAX_CONE: usize = 16;
const MAX_LEAVES: usize = 5;

pub struct Cone {
    pub selected: BTreeSet<usize>,
    pub leaves: Vec<MirVReg>,
    pub target: u32,
    pub nvars: u8,
    pub ty: Ty,
}

pub fn is_bit_integer(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(IntKind::I64 | IntKind::U64))
}

pub fn operands(instr: &MirInstr) -> Vec<MirVReg> {
    match instr {
        MirInstr::Binary { left, right, .. } => vec![*left, *right],
        MirInstr::Unary { operand, .. } => vec![*operand],
        _ => Vec::new(),
    }
}

pub fn eligible(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Binary { dest, op, .. } if op_supported(*op) => Some(*dest),
        MirInstr::Unary {
            dest,
            op: UnaryOp::BitNot,
            ..
        } => Some(*dest),
        _ => None,
    }
}

fn combine_sig(op: BinaryOp, left: u32, right: u32, full: u32) -> u32 {
    let value = match op {
        BinaryOp::BitAnd => left & right,
        BinaryOp::BitOr => left | right,
        BinaryOp::BitXor => left ^ right,
        _ => 0,
    };
    value & full
}

pub fn collect_cone(
    block: &MirBlock,
    root_position: usize,
    local_defs: &HashMap<MirVReg, usize>,
    defs: &[u32],
    uses: &[u32],
) -> Option<(BTreeSet<usize>, BTreeSet<MirVReg>)> {
    let root_instr = block.instrs.get(root_position)?;
    let mut selected = BTreeSet::new();
    selected.insert(root_position);
    let mut leaves = BTreeSet::new();
    let mut pending = operands(root_instr);
    let mut visited = HashSet::new();
    while let Some(reg) = pending.pop() {
        if !visited.insert(reg) {
            continue;
        }
        let Some(&position) = local_defs.get(&reg) else {
            if defs.get(reg.index()).copied().unwrap_or(0) > 1 {
                return None;
            }
            leaves.insert(reg);
            continue;
        };
        if position < root_position
            && defs.get(reg.index()).copied() == Some(1)
            && uses.get(reg.index()).copied() == Some(1)
        {
            selected.insert(position);
            if selected.len() > MAX_CONE {
                return None;
            }
            pending.extend(operands(block.instrs.get(position)?));
        } else {
            leaves.insert(reg);
        }
    }
    if leaves.len() > MAX_LEAVES {
        return None;
    }
    Some((selected, leaves))
}

pub fn verify_types(
    function: &MirFunction,
    block: &MirBlock,
    selected: &BTreeSet<usize>,
    leaves: &[MirVReg],
    root: MirVReg,
) -> Option<Ty> {
    let ty = function.vregs.get(root.index())?.ty.clone();
    if !is_bit_integer(&ty) {
        return None;
    }
    for leaf in leaves {
        if function.vregs.get(leaf.index())?.ty != ty {
            return None;
        }
    }
    for position in selected {
        let instr = block.instrs.get(*position)?;
        for reg in operands(instr) {
            if function.vregs.get(reg.index())?.ty != ty {
                return None;
            }
        }
    }
    Some(ty)
}

fn target_signature(
    block: &MirBlock,
    selected: &BTreeSet<usize>,
    leaves: &[MirVReg],
    root: MirVReg,
) -> Option<(u32, u8)> {
    let nvars = u8::try_from(leaves.len()).ok()?;
    if nvars > 5 {
        return None;
    }
    let rows = 1_u32 << nvars;
    let full = if rows >= 32 {
        u32::MAX
    } else {
        (1_u32 << rows) - 1
    };
    let mut sigs: HashMap<MirVReg, u32> = HashMap::new();
    for (index, reg) in leaves.iter().enumerate() {
        let mut sig = 0_u32;
        for assignment in 0..rows {
            if (assignment >> index) & 1 != 0 {
                sig |= 1_u32 << assignment;
            }
        }
        sigs.insert(*reg, sig & full);
    }
    for position in selected {
        let instr = block.instrs.get(*position)?;
        let dest = eligible(instr)?;
        let sig = match instr {
            MirInstr::Binary {
                op, left, right, ..
            } => combine_sig(*op, *sigs.get(left)?, *sigs.get(right)?, full),
            MirInstr::Unary { operand, .. } => (!*sigs.get(operand)?) & full,
            _ => return None,
        };
        sigs.insert(dest, sig);
    }
    Some((*sigs.get(&root)?, nvars))
}

pub fn build_cone(
    function: &MirFunction,
    block: &MirBlock,
    selected: BTreeSet<usize>,
    leaves_set: BTreeSet<MirVReg>,
    root: MirVReg,
) -> Option<Cone> {
    let leaf_list: Vec<MirVReg> = leaves_set.into_iter().collect();
    let ty = verify_types(function, block, &selected, &leaf_list, root)?;
    let (target, nvars) = target_signature(block, &selected, &leaf_list, root)?;
    Some(Cone {
        selected,
        leaves: leaf_list,
        target,
        nvars,
        ty,
    })
}
