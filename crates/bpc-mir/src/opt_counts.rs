use crate::ids::MirVReg;
use crate::ir::MirFunction;
use crate::opt_string_cfg::{instr_uses, term_uses};

fn bump(counts: &mut [u32], reg: MirVReg) {
    if let Some(slot) = counts.get_mut(reg.index()) {
        *slot = slot.saturating_add(1);
    }
}

pub fn definition_counts(function: &MirFunction, include_params: bool) -> Vec<u32> {
    let mut counts = vec![0_u32; function.vregs.len()];
    if include_params {
        for param in &function.params {
            bump(&mut counts, *param);
        }
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                bump(&mut counts, dest);
            }
        }
    }
    counts
}

pub fn use_counts(function: &MirFunction) -> Vec<u32> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            for reg in instr_uses(instr) {
                bump(&mut counts, reg);
            }
        }
        for reg in term_uses(block.terminator.as_ref()) {
            bump(&mut counts, reg);
        }
    }
    counts
}
