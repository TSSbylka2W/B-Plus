use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_inline::resolve_functions;
use crate::opt_string_cfg::{instr_uses, term_uses};
use bpc_hir::FunctionId;
use std::collections::{HashMap, HashSet};

pub fn escaped_functions(
    functions: &[MirFunction],
    builtins: &HashSet<FunctionId>,
) -> HashSet<FunctionId> {
    let mut escaped = HashSet::new();
    for function in functions {
        let resolved = resolve_functions(function);
        scan_function(function, &resolved, builtins, &mut escaped);
    }
    escaped
}

fn scan_function(
    function: &MirFunction,
    resolved: &HashMap<MirVReg, FunctionId>,
    builtins: &HashSet<FunctionId>,
    escaped: &mut HashSet<FunctionId>,
) {
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::FuncAddr { dest, function } = instr
                && !resolved.contains_key(dest)
                && !builtins.contains(function)
            {
                escaped.insert(*function);
            }
            scan_instr_uses(instr, resolved, escaped);
        }
        for reg in term_uses(block.terminator.as_ref()) {
            mark(resolved, reg, escaped);
        }
    }
}

fn scan_instr_uses(
    instr: &MirInstr,
    resolved: &HashMap<MirVReg, FunctionId>,
    escaped: &mut HashSet<FunctionId>,
) {
    match instr {
        MirInstr::Call { args, sret, .. } => {
            for reg in args.iter().copied().chain(sret.iter().copied()) {
                mark(resolved, reg, escaped);
            }
        }
        MirInstr::Copy { dest, source } => {
            if let Some(target) = resolved.get(source).copied()
                && !resolved.contains_key(dest)
            {
                escaped.insert(target);
            }
        }
        _ => {
            for reg in instr_uses(instr) {
                mark(resolved, reg, escaped);
            }
        }
    }
}

fn mark(resolved: &HashMap<MirVReg, FunctionId>, reg: MirVReg, escaped: &mut HashSet<FunctionId>) {
    if let Some(target) = resolved.get(&reg).copied() {
        escaped.insert(target);
    }
}

pub fn param_redefined(function: &MirFunction, param: MirVReg) -> bool {
    function.blocks.iter().any(|block| {
        block
            .instrs
            .iter()
            .any(|instr| crate::opt::defined_vreg(instr) == Some(param))
    })
}

pub fn entry_function(function: &MirFunction) -> bool {
    matches!(function.name.as_str(), "main" | "__bpc_main")
}

pub fn terminator_remap(
    terminator: &MirTerminator,
    map: &HashMap<MirVReg, MirVReg>,
) -> MirTerminator {
    match terminator {
        MirTerminator::Goto(target) => MirTerminator::Goto(*target),
        MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        } => MirTerminator::Branch {
            condition: map.get(condition).copied().unwrap_or(*condition),
            then_block: *then_block,
            else_block: *else_block,
        },
        MirTerminator::Return(value) => {
            MirTerminator::Return(value.map(|reg| map.get(&reg).copied().unwrap_or(reg)))
        }
        MirTerminator::Unreachable => MirTerminator::Unreachable,
    }
}
