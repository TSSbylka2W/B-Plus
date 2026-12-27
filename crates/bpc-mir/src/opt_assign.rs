use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use bpc_typecheck::Ty;

pub fn coalesce_into_def(function: &mut MirFunction) {
    let (defs, uses) = count_regs(function);
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    for block in &mut function.blocks {
        coalesce_block(&types, &defs, &uses, block);
    }
}

fn coalesce_block(types: &[Ty], defs: &[u32], uses: &[u32], block: &mut crate::ir::MirBlock) {
    let mut index = 0;
    while index + 1 < block.instrs.len() {
        let (target, source) = if let MirInstr::Copy { dest, source } = &block.instrs[index + 1] {
            (*dest, *source)
        } else {
            index += 1;
            continue;
        };
        let temp = match &block.instrs[index] {
            MirInstr::Binary { dest, .. }
            | MirInstr::VectorCompare { dest, .. }
            | MirInstr::Unary { dest, .. }
            | MirInstr::Cast { dest, .. } => *dest,
            _ => {
                index += 1;
                continue;
            }
        };
        if source != temp {
            index += 1;
            continue;
        }
        if can_coalesce(types, defs, uses, temp, target)
            && replace_dest(&mut block.instrs[index], target)
        {
            block.instrs.remove(index + 1);
        }
        index += 1;
    }
}

fn can_coalesce(types: &[Ty], defs: &[u32], uses: &[u32], temp: MirVReg, target: MirVReg) -> bool {
    if temp == target
        || defs.get(temp.index()).copied() != Some(1)
        || uses.get(temp.index()).copied() != Some(1)
    {
        return false;
    }
    let temp_ty = types.get(temp.index());
    let target_ty = types.get(target.index()).unwrap_or(&Ty::Any);
    matches!(temp_ty, Some(ty) if ty == target_ty)
}

fn replace_dest(instr: &mut MirInstr, target: MirVReg) -> bool {
    match instr {
        MirInstr::Binary { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. } => {
            *dest = target;
            true
        }
        _ => false,
    }
}

fn count_regs(function: &MirFunction) -> (Vec<u32>, Vec<u32>) {
    let mut defs = vec![0_u32; function.vregs.len()];
    let mut uses = vec![0_u32; function.vregs.len()];
    for param in &function.params {
        bump(&mut defs, *param);
    }
    if let Some(sret) = function.sret {
        bump(&mut defs, sret);
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = defined_vreg(instr) {
                bump(&mut defs, dest);
            }
            count_uses(instr, &mut uses);
        }
        count_terminator(block.terminator.as_ref(), &mut uses);
    }
    (defs, uses)
}

fn bump(counts: &mut [u32], reg: MirVReg) {
    if let Some(count) = counts.get_mut(reg.index()) {
        *count = count.saturating_add(1);
    }
}

fn count_uses(instr: &MirInstr, uses: &mut [u32]) {
    let mut add = |reg: MirVReg| bump(uses, reg);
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
        } => add(*source),
        MirInstr::Cast { operand, .. } => add(*operand),
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorBinary { left, right, .. }
        | MirInstr::VectorSimd { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => {
            add(*left);
            add(*right);
        }
        MirInstr::VectorUnary { dest, operand, .. } => {
            add(*dest);
            add(*operand);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            add(*source);
            add(*byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            add(*dest);
            add(*data);
            add(*table);
        }
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            add(*callee);
            for arg in args {
                add(*arg);
            }
            if let Some(value) = sret {
                add(*value);
            }
        }
        MirInstr::Offset { base, .. }
        | MirInstr::Load { address: base, .. }
        | MirInstr::LoadBe { address: base, .. }
        | MirInstr::Zero { address: base, .. } => add(*base),
        MirInstr::Index { base, index, .. } => {
            add(*base);
            add(*index);
        }
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            add(*address);
            add(*value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            add(*dest);
            add(*source);
        }
        MirInstr::BoundsCheck { index, length } => {
            add(*index);
            add(*length);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            add(*condition);
            add(*then_value);
            add(*else_value);
        }
        MirInstr::Prefetch { address, .. } => add(*address),
    }
}

fn count_terminator(terminator: Option<&MirTerminator>, uses: &mut [u32]) {
    match terminator {
        Some(MirTerminator::Branch { condition, .. }) => bump(uses, *condition),
        Some(MirTerminator::Return(Some(value))) => bump(uses, *value),
        _ => {}
    }
}
