use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use bpc_parser::ast::UnaryOp;
use bpc_typecheck::{IntKind, Ty};

pub fn instr_uses(instr: &MirInstr) -> Vec<MirVReg> {
    let mut uses = Vec::new();
    collect_instr_uses(instr, &mut uses);
    uses
}

pub fn collect_instr_uses(instr: &MirInstr, uses: &mut Vec<MirVReg>) {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
        MirInstr::Copy { source, .. }
        | MirInstr::Unary {
            operand: source, ..
        }
        | MirInstr::Cast {
            operand: source, ..
        } => uses.push(*source),
        MirInstr::VectorUnary { dest, operand, .. } => {
            uses.push(*dest);
            uses.push(*operand);
        }
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => {
            uses.push(*left);
            uses.push(*right);
        }
        MirInstr::VectorBinary {
            dest, left, right, ..
        }
        | MirInstr::VectorSimd {
            dest, left, right, ..
        } => {
            uses.push(*dest);
            uses.push(*left);
            uses.push(*right);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            uses.push(*source);
            uses.push(*byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            uses.push(*dest);
            uses.push(*data);
            uses.push(*table);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            uses.push(*condition);
            uses.push(*then_value);
            uses.push(*else_value);
        }
        MirInstr::Offset { base, .. } => uses.push(*base),
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            uses.push(*callee);
            uses.extend(args.iter().copied());
            if let Some(sret) = sret {
                uses.push(*sret);
            }
        }
        MirInstr::Index { base, index, .. } => {
            uses.push(*base);
            uses.push(*index);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => {
            uses.push(*address);
        }
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            uses.push(*address);
            uses.push(*value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            uses.push(*dest);
            uses.push(*source);
        }
        MirInstr::BoundsCheck { index, length } => {
            uses.push(*index);
            uses.push(*length);
        }
    }
}

pub fn term_uses(terminator: Option<&MirTerminator>) -> Vec<MirVReg> {
    match terminator {
        Some(MirTerminator::Branch { condition, .. }) => vec![*condition],
        Some(MirTerminator::Return(Some(value))) => vec![*value],
        _ => Vec::new(),
    }
}

pub fn successors(function: &MirFunction) -> Vec<Vec<usize>> {
    let blocks = function.blocks.len();
    let mut result = vec![Vec::new(); blocks];
    for (index, block) in function.blocks.iter().enumerate() {
        match block.terminator.as_ref() {
            Some(MirTerminator::Goto(target)) => {
                if let Some(list) = result.get_mut(index) {
                    list.push(target.index());
                }
            }
            Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) => {
                if let Some(list) = result.get_mut(index) {
                    list.push(then_block.index());
                    list.push(else_block.index());
                }
            }
            _ => {}
        }
    }
    result
}

pub fn vtype(function: &MirFunction, reg: MirVReg) -> &Ty {
    function
        .vregs
        .get(reg.index())
        .map_or(&Ty::Any, |info| &info.ty)
}

pub fn pointerish(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::String
            | Ty::Ptr(_)
            | Ty::Ref(_)
            | Ty::MutRef(_)
            | Ty::Null
            | Ty::Int(IntKind::I64 | IntKind::U64)
    )
}

pub fn llvm_ptr_type(ty: &Ty) -> bool {
    matches!(ty, Ty::String | Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_))
}

pub fn is_alias_unary(op: UnaryOp) -> bool {
    matches!(
        op,
        UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference
    )
}

pub fn new_vreg(function: &mut MirFunction, ty: Ty) -> MirVReg {
    let index = function.vregs.len();
    function.vregs.push(MirVRegInfo {
        ty,
        unique: false,
        disjoint: false,
    });
    MirVReg::new(index)
}

pub struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    pub fn new(count: usize) -> Self {
        Self {
            parent: (0..count).collect(),
        }
    }

    pub fn find(&self, index: usize) -> usize {
        let count = self.parent.len();
        if count == 0 {
            return 0;
        }
        let mut current = index.min(count - 1);
        for _ in 0..count {
            let next = self.parent.get(current).copied().unwrap_or(current);
            if next == current {
                return current;
            }
            current = next;
        }
        current
    }

    pub fn union(&mut self, left: usize, right: usize) {
        let a = self.find(left);
        let b = self.find(right);
        if a != b {
            let low = a.min(b);
            let high = a.max(b);
            if let Some(slot) = self.parent.get_mut(high) {
                *slot = low;
            }
        }
    }
}

pub fn alias_roots(function: &MirFunction) -> Vec<usize> {
    let count = function.vregs.len();
    let mut set = UnionFind::new(count);
    for block in &function.blocks {
        for instr in &block.instrs {
            match instr {
                MirInstr::Copy { dest, source } => set.union(dest.index(), source.index()),
                MirInstr::Unary { dest, op, operand } if is_alias_unary(*op) => {
                    set.union(dest.index(), operand.index());
                }
                MirInstr::Cast {
                    dest,
                    operand,
                    target,
                } => {
                    if pointerish(vtype(function, *operand)) && pointerish(target) {
                        set.union(dest.index(), operand.index());
                    }
                }
                MirInstr::Select {
                    dest,
                    then_value,
                    else_value,
                    ..
                } => {
                    if llvm_ptr_type(vtype(function, *dest)) {
                        set.union(dest.index(), then_value.index());
                        set.union(dest.index(), else_value.index());
                    }
                }
                MirInstr::Offset { dest, base, .. } | MirInstr::Index { dest, base, .. } => {
                    set.union(dest.index(), base.index());
                }
                _ => {}
            }
        }
    }
    (0..count).map(|index| set.find(index)).collect()
}

pub fn class_members(roots: &[usize]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); roots.len()];
    for (index, root) in roots.iter().enumerate() {
        if let Some(group) = groups.get_mut(*root) {
            group.push(index);
        }
    }
    groups
}
