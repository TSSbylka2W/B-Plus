use crate::ir::{MirFunction, MirInstr};
use crate::opt_string_cfg::new_vreg;
use bpc_hir::FunctionId;
use bpc_typecheck::Ty;
use std::collections::HashMap;

pub fn rewrite_caller(caller: &mut MirFunction, entries: &[(usize, usize, FunctionId)]) -> usize {
    let mut blocks: HashMap<usize, HashMap<usize, FunctionId>> = HashMap::new();
    for (block, position, id) in entries {
        blocks.entry(*block).or_default().insert(*position, *id);
    }
    let mut rewritten = 0;
    for (block_index, map) in blocks {
        let Some(block) = caller.blocks.get_mut(block_index) else {
            continue;
        };
        let old = std::mem::take(&mut block.instrs);
        let mut output = Vec::with_capacity(old.len().saturating_add(map.len()));
        for (position, mut instr) in old.into_iter().enumerate() {
            if let Some(&id) = map.get(&position)
                && let MirInstr::Call { callee, .. } = &mut instr
            {
                let ty = caller
                    .vregs
                    .get(callee.index())
                    .map_or(Ty::Any, |info| info.ty.clone());
                let dest = new_vreg(caller, ty);
                output.push(MirInstr::FuncAddr { dest, function: id });
                *callee = dest;
                rewritten += 1;
            }
            output.push(instr);
        }
        if let Some(block) = caller.blocks.get_mut(block_index) {
            block.instrs = output;
        }
    }
    rewritten
}
