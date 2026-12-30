use super::*;
pub fn end_available(
    function: &MirFunction,
    end: MirVReg,
    header: usize,
    preheader: usize,
    dominators: &Dominators,
) -> Option<bool> {
    if function.params.contains(&end) {
        return Some(false);
    }
    let mut state = 0_u8;
    for (block_index, block) in function.blocks.iter().enumerate() {
        for instr in &block.instrs {
            if instr_dest(instr) != Some(end) {
                continue;
            }
            if block_index == header {
                if state != 0 || !matches!(instr, MirInstr::Const { .. }) {
                    return None;
                }
                state = 2;
            } else {
                if state == 2 || !dominators.dominates(block_index, preheader) {
                    return None;
                }
                state = 1;
            }
        }
    }
    match state {
        2 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

pub fn is_i64(function: &MirFunction, reg: MirVReg) -> bool {
    let ty = function.vregs.get(reg.index()).map(|info| &info.ty);
    matches!(ty, Some(Ty::Int(IntKind::I64)))
}
