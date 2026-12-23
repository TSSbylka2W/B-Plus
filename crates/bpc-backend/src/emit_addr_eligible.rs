use bpc_mir::{MirFunction, MirInstr, MirTerminator, MirVReg};

pub fn eligible(function: &MirFunction) -> Vec<bool> {
    let count = function.vregs.len();
    let mut defs = vec![0_u8; count];
    let mut def_block = vec![usize::MAX; count];
    let mut ok = vec![false; count];
    for (block_index, block) in function.blocks.iter().enumerate() {
        for instr in &block.instrs {
            let Some(dest) = crate::emit_util::written_dest(instr) else {
                continue;
            };
            let index = dest.index();
            if index >= count {
                continue;
            }
            defs[index] = defs[index].saturating_add(1);
            def_block[index] = block_index;
            ok[index] = matches!(
                instr,
                MirInstr::SlotAddr { .. }
                    | MirInstr::GlobalAddr { .. }
                    | MirInstr::Offset { .. }
                    | MirInstr::Index { .. }
            );
        }
    }
    for (block_index, block) in function.blocks.iter().enumerate() {
        for instr in &block.instrs {
            classify_uses(instr, block_index, &def_block, &mut ok);
        }
        if let Some(terminator) = &block.terminator {
            match terminator {
                MirTerminator::Branch { condition, .. } => {
                    mark_value(*condition, block_index, &def_block, &mut ok);
                }
                MirTerminator::Return(Some(value)) => {
                    mark_value(*value, block_index, &def_block, &mut ok);
                }
                _ => {}
            }
        }
    }
    for index in 0..count {
        if defs[index] != 1 {
            ok[index] = false;
        }
    }
    ok
}

fn mark_address(reg: MirVReg, block: usize, def_block: &[usize], ok: &mut [bool]) {
    let index = reg.index();
    if index >= ok.len() {
        return;
    }
    ok[index] &= def_block[index] == block;
}

fn mark_value(reg: MirVReg, _block: usize, _def_block: &[usize], ok: &mut [bool]) {
    if let Some(slot) = ok.get_mut(reg.index()) {
        *slot = false;
    }
}

fn classify_uses(instr: &MirInstr, block: usize, def_block: &[usize], ok: &mut [bool]) {
    match instr {
        MirInstr::Load { address, .. } | MirInstr::LoadBe { address, .. } => {
            mark_address(*address, block, def_block, ok);
        }
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            mark_address(*address, block, def_block, ok);
            mark_value(*value, block, def_block, ok);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            mark_address(*dest, block, def_block, ok);
            mark_address(*source, block, def_block, ok);
        }
        MirInstr::VectorBinary {
            dest, left, right, ..
        }
        | MirInstr::VectorSimd {
            dest, left, right, ..
        } => {
            mark_address(*dest, block, def_block, ok);
            mark_address(*left, block, def_block, ok);
            mark_address(*right, block, def_block, ok);
        }
        MirInstr::VectorUnary { dest, operand, .. } => {
            mark_address(*dest, block, def_block, ok);
            mark_address(*operand, block, def_block, ok);
        }
        MirInstr::VectorCompare { left, right, .. } => {
            mark_address(*left, block, def_block, ok);
            mark_address(*right, block, def_block, ok);
        }
        MirInstr::Zero { address, .. } => mark_address(*address, block, def_block, ok),
        MirInstr::Copy { source, .. } => mark_value(*source, block, def_block, ok),
        MirInstr::Binary { left, right, .. } => {
            mark_value(*left, block, def_block, ok);
            mark_value(*right, block, def_block, ok);
        }
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => {
            mark_value(*operand, block, def_block, ok);
        }
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            mark_value(*callee, block, def_block, ok);
            for arg in args {
                mark_value(*arg, block, def_block, ok);
            }
            if let Some(value) = sret {
                mark_value(*value, block, def_block, ok);
            }
        }
        MirInstr::Offset { base, .. } => mark_value(*base, block, def_block, ok),
        MirInstr::Index { base, index, .. } => {
            mark_value(*base, block, def_block, ok);
            mark_value(*index, block, def_block, ok);
        }
        MirInstr::BoundsCheck { index, length } => {
            mark_value(*index, block, def_block, ok);
            mark_value(*length, block, def_block, ok);
        }
        MirInstr::Prefetch { address, .. } => {
            mark_value(*address, block, def_block, ok);
        }
        _ => {}
    }
}
