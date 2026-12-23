use crate::ir::{MirInstr, MirProgram, MirTerminator};
use crate::opt_return_regs::{all_regs, instruction_value_regs};
use bpc_hir::FunctionId;
use std::collections::HashSet;

pub(super) fn escaped_functions(
    program: &MirProgram,
    user_ids: &HashSet<FunctionId>,
) -> HashSet<FunctionId> {
    let mut escaped = HashSet::new();
    let mut unknown_call = false;
    for function in &program.functions {
        let resolved = crate::opt_inline::resolve_functions(function);
        for block in &function.blocks {
            for instr in &block.instrs {
                if let MirInstr::Call { callee, args, .. } = instr {
                    for arg in args {
                        if let Some(target) = resolved.get(arg).copied() {
                            escaped.insert(target);
                        }
                    }
                    if !resolved.contains_key(callee) {
                        unknown_call = true;
                    }
                }
                if let MirInstr::Copy { dest, source } = instr
                    && let Some(id) = resolved.get(source).copied()
                    && !resolved.contains_key(dest)
                {
                    escaped.insert(id);
                }
                for reg in instruction_value_regs(instr) {
                    if let Some(id) = resolved.get(&reg).copied() {
                        escaped.insert(id);
                    }
                }
            }
            if let Some(MirTerminator::Return(Some(value))) = &block.terminator
                && let Some(id) = resolved.get(value).copied()
            {
                escaped.insert(id);
            }
        }
        for instr in function.blocks.iter().flat_map(|block| block.instrs.iter()) {
            if let MirInstr::FuncAddr { .. } | MirInstr::Call { .. } | MirInstr::Copy { .. } = instr
            {
                continue;
            }
            for reg in all_regs(instr) {
                if let Some(id) = resolved.get(&reg).copied() {
                    escaped.insert(id);
                }
            }
        }
    }
    if unknown_call {
        return user_ids.clone();
    }
    escaped
}
