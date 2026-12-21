use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirProgram, MirTerminator};
use crate::opt::defined_vreg;
use crate::opt_inline::resolve_functions;
use crate::opt_string_cfg::{is_alias_unary, pointerish, vtype};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_typecheck::Ty;
use std::collections::{HashMap, HashSet};

pub fn fresh_builtin(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::StrConcat
            | BuiltinFunction::I64ToString
            | BuiltinFunction::MemAlloc
            | BuiltinFunction::MemAllocZeroed
    )
}

pub fn call_is_fresh(
    callee: MirVReg,
    callees: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    fresh: &HashSet<FunctionId>,
) -> bool {
    let Some(id) = callees.get(&callee).copied() else {
        return false;
    };
    if let Some(kind) = builtins.get(&id).copied() {
        return fresh_builtin(kind);
    }
    fresh.contains(&id)
}

pub fn fresh_functions(
    program: &MirProgram,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> HashSet<FunctionId> {
    let mut fresh = HashSet::new();
    loop {
        let mut changed = false;
        for function in &program.functions {
            if function.secret || fresh.contains(&function.id) {
                continue;
            }
            if !matches!(function.return_type, Ty::String) {
                continue;
            }
            let owned = owned_vregs(function, builtins, &fresh);
            if returns_all_owned(function, &owned) {
                fresh.insert(function.id);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    fresh
}

pub fn owned_vregs(
    function: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    fresh: &HashSet<FunctionId>,
) -> Vec<bool> {
    let vars = function.vregs.len();
    let callees = resolve_functions(function);
    let mut owned = vec![false; vars];
    loop {
        let mut next = vec![true; vars];
        let mut has_def = vec![false; vars];
        for block in &function.blocks {
            for instr in &block.instrs {
                let Some(dest) = defined_vreg(instr) else {
                    continue;
                };
                if let Some(slot) = has_def.get_mut(dest.index()) {
                    *slot = true;
                }
                if let Some(slot) = next.get_mut(dest.index()) {
                    *slot &= instr_owned(instr, &owned, function, &callees, builtins, fresh);
                }
            }
        }
        for (slot, has) in next.iter_mut().zip(has_def.iter()) {
            if !*has {
                *slot = false;
            }
        }
        if next == owned {
            break;
        }
        owned = next;
    }
    owned
}

pub fn maybe_owned_vregs(
    function: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    fresh: &HashSet<FunctionId>,
) -> Vec<bool> {
    let vars = function.vregs.len();
    let callees = resolve_functions(function);
    let mut owned = vec![false; vars];
    loop {
        let mut next = owned.clone();
        for block in &function.blocks {
            for instr in &block.instrs {
                let Some(dest) = defined_vreg(instr) else {
                    continue;
                };
                if dest.index() >= vars {
                    continue;
                }
                if instr_maybe_owned(instr, &owned, function, &callees, builtins, fresh) {
                    next[dest.index()] = true;
                }
            }
        }
        if next == owned {
            break;
        }
        owned = next;
    }
    owned
}

fn instr_maybe_owned(
    instr: &MirInstr,
    owned: &[bool],
    function: &MirFunction,
    callees: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    fresh: &HashSet<FunctionId>,
) -> bool {
    match instr {
        MirInstr::Copy { source, .. } => owned.get(source.index()).copied().unwrap_or(false),
        MirInstr::Unary { op, operand, .. } if is_alias_unary(*op) => {
            owned.get(operand.index()).copied().unwrap_or(false)
        }
        MirInstr::Cast {
            operand, target, ..
        } => {
            let source = vtype(function, *operand);
            pointerish(source)
                && pointerish(target)
                && owned.get(operand.index()).copied().unwrap_or(false)
        }
        MirInstr::Select {
            then_value,
            else_value,
            ..
        } => {
            owned.get(then_value.index()).copied().unwrap_or(false)
                || owned.get(else_value.index()).copied().unwrap_or(false)
        }
        MirInstr::Call { callee, .. } => call_is_fresh(*callee, callees, builtins, fresh),
        _ => false,
    }
}

fn instr_owned(
    instr: &MirInstr,
    owned: &[bool],
    function: &MirFunction,
    callees: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    fresh: &HashSet<FunctionId>,
) -> bool {
    match instr {
        MirInstr::Copy { source, .. } => owned.get(source.index()).copied().unwrap_or(false),
        MirInstr::Unary { op, operand, .. } if is_alias_unary(*op) => {
            owned.get(operand.index()).copied().unwrap_or(false)
        }
        MirInstr::Cast {
            operand, target, ..
        } => {
            let source = vtype(function, *operand);
            pointerish(source)
                && pointerish(target)
                && owned.get(operand.index()).copied().unwrap_or(false)
        }
        MirInstr::Select {
            then_value,
            else_value,
            ..
        } => {
            owned.get(then_value.index()).copied().unwrap_or(false)
                && owned.get(else_value.index()).copied().unwrap_or(false)
        }
        MirInstr::Call { callee, .. } => call_is_fresh(*callee, callees, builtins, fresh),
        _ => false,
    }
}

fn returns_all_owned(function: &MirFunction, owned: &[bool]) -> bool {
    let mut count = 0_usize;
    for block in &function.blocks {
        match block.terminator.as_ref() {
            Some(MirTerminator::Return(Some(value))) => {
                count += 1;
                if !owned.get(value.index()).copied().unwrap_or(false) {
                    return false;
                }
            }
            Some(MirTerminator::Return(None)) => return false,
            _ => {}
        }
    }
    count > 0
}
