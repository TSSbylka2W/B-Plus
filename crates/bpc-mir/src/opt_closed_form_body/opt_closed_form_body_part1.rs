use super::{MirFunction, MirVReg, HashSet, collect_uses, MirTerminator, Ty, IntKind};
pub fn guard_live_out(
    function: &MirFunction,
    loop_blocks: &[usize],
    index: MirVReg,
    sum: MirVReg,
    exit: usize,
) -> Option<()> {
    let mut defs = HashSet::new();
    for &body in loop_blocks {
        for instr in &function.blocks.get(body)?.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                defs.insert(dest);
            }
        }
    }
    defs.remove(&index);
    defs.remove(&sum);
    if defs.is_empty() {
        return Some(());
    }
    for (block_index, block) in function.blocks.iter().enumerate() {
        if loop_blocks.contains(&block_index) {
            continue;
        }
        let mut uses = HashSet::new();
        for instr in &block.instrs {
            collect_uses(instr, &mut uses);
        }
        match block.terminator.as_ref() {
            Some(MirTerminator::Branch { condition, .. }) => {
                uses.insert(*condition);
            }
            Some(MirTerminator::Return(Some(value))) => {
                uses.insert(*value);
            }
            _ => {}
        }
        if !uses.is_disjoint(&defs) {
            return None;
        }
    }
    if exit >= function.blocks.len() {
        return None;
    }
    Some(())
}

pub fn is_i64(function: &MirFunction, reg: MirVReg) -> bool {
    matches!(
        function.vregs.get(reg.index()).map(|info| &info.ty),
        Some(Ty::Int(IntKind::I64))
    )
}
