use crate::gpu_inline_remap::{Remap, remap_instr};
use crate::error::BackendError;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{
    MirBlock, MirBlockId, MirFunction, MirInstr, MirProgram, MirTerminator, MirVReg,
};
use std::collections::HashMap;

const MAX_ROUNDS: usize = 2048;
const MAX_VREGS: usize = 262_144;

pub(crate) fn inline_for_kernel(
    program: &MirProgram,
    function: &MirFunction,
) -> Result<MirFunction, BackendError> {
    let builtins: HashMap<FunctionId, BuiltinFunction> =
        program.builtins.iter().copied().collect();
    let mut out = function.clone();
    let mut rounds = 0usize;
    loop {
        let Some(job) = find_user_call(program, &out, &builtins)? else {
            return Ok(out);
        };
        rounds += 1;
        if rounds > MAX_ROUNDS || out.vregs.len() > MAX_VREGS {
            return Err(BackendError::new(format!(
                "kernel `{}`: recursive or excessively deep device call graph",
                function.name
            )));
        }
        inline_call(program, &mut out, job)?;
    }
}

struct CallJob {
    block: usize,
    instr: usize,
    callee: FunctionId,
    dest: Option<MirVReg>,
    args: Vec<MirVReg>,
}

fn find_user_call(
    program: &MirProgram,
    function: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Result<Option<CallJob>, BackendError> {
    let targets = func_targets(function);
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (instr_index, instr) in block.instrs.iter().enumerate() {
            let MirInstr::Call {
                dest,
                callee,
                args,
                sret,
            } = instr
            else {
                continue;
            };
            let Some(target) = targets.get(callee.index()).copied().flatten() else {
                continue;
            };
            if builtins.contains_key(&target) {
                continue;
            }
            if sret.is_some() {
                return Err(BackendError::new(format!(
                    "kernel `{}`: aggregate sret calls are not supported on device",
                    function.name
                )));
            }
            if !program.functions.iter().any(|item| item.id == target) {
                return Err(BackendError::new(format!(
                    "kernel `{}`: call target is neither a device function nor a GPU intrinsic",
                    function.name
                )));
            }
            return Ok(Some(CallJob {
                block: block_index,
                instr: instr_index,
                callee: target,
                dest: *dest,
                args: args.clone(),
            }));
        }
    }
    Ok(None)
}

pub(crate) fn func_targets(function: &MirFunction) -> Vec<Option<FunctionId>> {
    let mut targets = vec![None; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::FuncAddr { dest, function } = instr {
                set_target(&mut targets, *dest, *function);
            }
        }
    }
    loop {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                if let MirInstr::Copy { dest, source } = instr {
                    let source_index = source.index();
                    let value = targets.get(source_index).copied().flatten();
                    if let Some(value) = value
                        && targets.get(dest.index()).copied().flatten() != Some(value)
                    {
                        set_target(&mut targets, *dest, value);
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            return targets;
        }
    }
}

fn set_target(targets: &mut [Option<FunctionId>], dest: MirVReg, value: FunctionId) {
    if let Some(slot) = targets.get_mut(dest.index()) {
        *slot = Some(value);
    }
}

fn inline_call(
    program: &MirProgram,
    out: &mut MirFunction,
    job: CallJob,
) -> Result<(), BackendError> {
    let Some(callee) = program
        .functions
        .iter()
        .find(|item| item.id == job.callee)
        .cloned()
    else {
        return Err(BackendError::new("missing device callee"));
    };
    let vreg_offset = out.vregs.len();
    let slot_offset = out.slots.len();
    out.vregs.extend(callee.vregs.iter().cloned());
    out.slots.extend(callee.slots.iter().cloned());
    let cont_index = out.blocks.len();
    let callee_base = cont_index + 1;
    let remap = Remap {
        vregs: vreg_offset,
        slots: slot_offset,
        blocks: callee_base,
    };
    let Some(original) = out.blocks.get(job.block).cloned() else {
        return Err(BackendError::new("missing caller block during inlining"));
    };
    if job.instr >= original.instrs.len() {
        return Err(BackendError::new("invalid call position during inlining"));
    }
    let mut prefix: Vec<MirInstr> = original.instrs.iter().take(job.instr).cloned().collect();
    let suffix: Vec<MirInstr> = original.instrs.iter().skip(job.instr + 1).cloned().collect();
    if callee.params.len() != job.args.len() {
        return Err(BackendError::new(format!(
            "kernel `{}`: device call arity mismatch for `{}`",
            out.name, callee.name
        )));
    }
    let entry_target = MirBlockId::new(callee_base + callee.entry.index());
    prefix.push(MirInstr::Copy {
        dest: MirVReg::new(0),
        source: MirVReg::new(0),
    });
    prefix.pop();
    let goto_entry = MirTerminator::Goto(entry_target);
    if let Some(block) = out.blocks.get_mut(job.block) {
        block.instrs = prefix;
        block.terminator = Some(goto_entry);
    }
    let cont_block = MirBlock {
        instrs: suffix,
        terminator: original.terminator.clone(),
    };
    out.blocks.push(cont_block);
    let cont_id = MirBlockId::new(cont_index);
    for (index, callee_block) in callee.blocks.iter().enumerate() {
        let mut block = remap_block(callee_block, &remap, job.dest, cont_id);
        if index == callee.entry.index() {
            let mut copies = Vec::with_capacity(callee.params.len());
            for (param, arg) in callee.params.iter().zip(&job.args) {
                copies.push(MirInstr::Copy {
                    dest: remap.vreg(*param),
                    source: *arg,
                });
            }
            copies.extend(block.instrs);
            block.instrs = copies;
        }
        out.blocks.push(block);
    }
    Ok(())
}


fn remap_block(
    block: &MirBlock,
    map: &Remap,
    dest: Option<MirVReg>,
    cont: MirBlockId,
) -> MirBlock {
    let instrs: Vec<MirInstr> = block
        .instrs
        .iter()
        .map(|instr| remap_instr(instr, map))
        .collect();
    let terminator = match &block.terminator {
        Some(MirTerminator::Goto(target)) => Some(MirTerminator::Goto(map.block(*target))),
        Some(MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        }) => Some(MirTerminator::Branch {
            condition: map.vreg(*condition),
            then_block: map.block(*then_block),
            else_block: map.block(*else_block),
        }),
        Some(MirTerminator::Return(value)) => {
            let mut out = Vec::new();
            if let (Some(dest), Some(value)) = (dest, value) {
                out.push(MirInstr::Copy {
                    dest,
                    source: map.vreg(*value),
                });
            }
            return MirBlock {
                instrs: instrs.into_iter().chain(out).collect(),
                terminator: Some(MirTerminator::Goto(cont)),
            };
        }
        Some(MirTerminator::Unreachable) | None => Some(MirTerminator::Unreachable),
    };
    MirBlock {
        instrs,
        terminator,
    }
}

