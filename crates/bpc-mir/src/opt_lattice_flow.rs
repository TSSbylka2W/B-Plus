use crate::ir::{MirFunction, MirTerminator};
use crate::opt_galois_sparse::SparseSolution;
use crate::opt_lattice_sparse::{Scratch, transfer_instr};
use bpc_typecheck::Ty;

pub fn fold_lattice_branches(function: &mut MirFunction) {
    let Some(solution) = crate::opt_galois_sparse::solve(function) else {
        return;
    };
    let SparseSolution { live, states } = solution;
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let mut scratch = Scratch::new(function.vregs.len());
    for index in 0..function.blocks.len() {
        let Some(state_vec) = states.get(index).and_then(Option::as_ref) else {
            continue;
        };
        let Some(live_list) = live.live_list.get(index) else {
            continue;
        };
        let Some(block) = function.blocks.get(index) else {
            continue;
        };
        scratch.load(live_list, state_vec);
        for instr in &block.instrs {
            transfer_instr(instr, &mut scratch, &types);
        }
        let Some(MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        }) = block.terminator.clone()
        else {
            continue;
        };
        let Some(taken) = scratch.get(condition).truth() else {
            continue;
        };
        let target = if taken { then_block } else { else_block };
        if let Some(block) = function.blocks.get_mut(index) {
            block.terminator = Some(MirTerminator::Goto(target));
        }
    }
}
