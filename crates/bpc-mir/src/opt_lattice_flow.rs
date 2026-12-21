use crate::ir::{MirFunction, MirTerminator};
use crate::opt_lattice::Fact;
use crate::opt_lattice_transfer::{get, transfer_instr};
use bpc_typecheck::Ty;

pub fn lattice_states(function: &MirFunction) -> Vec<Option<Vec<Fact>>> {
    crate::opt_galois::galois_states(function)
}

pub fn fold_lattice_branches(function: &mut MirFunction) {
    let states = lattice_states(function);
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let blocks = function.blocks.len();
    for index in 0..blocks {
        let Some(mut state) = states.get(index).cloned().flatten() else {
            continue;
        };
        let Some(block) = function.blocks.get(index) else {
            continue;
        };
        for instr in &block.instrs {
            transfer_instr(instr, &mut state, &types);
        }
        let Some(MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        }) = block.terminator.clone()
        else {
            continue;
        };
        let Some(taken) = get(&state, condition).truth() else {
            continue;
        };
        let target = if taken { then_block } else { else_block };
        if let Some(block) = function.blocks.get_mut(index) {
            block.terminator = Some(MirTerminator::Goto(target));
        }
    }
}
