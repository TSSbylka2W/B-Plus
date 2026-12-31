use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirProgram};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

pub struct GpuCalls<'a> {
    pub builtins: HashMap<FunctionId, BuiltinFunction>,
    pub refs: &'a HashMap<MirVReg, FunctionId>,
}

impl GpuCalls<'_> {
    pub fn at(&self, callee: MirVReg) -> Option<BuiltinFunction> {
        let id = self.refs.get(&callee)?;
        self.builtins.get(id).copied()
    }
}

pub fn builtin_map(program: &MirProgram) -> HashMap<FunctionId, BuiltinFunction> {
    program.builtins.iter().copied().collect()
}

pub fn function_refs(function: &MirFunction) -> HashMap<MirVReg, FunctionId> {
    let mut refs = HashMap::new();
    for _ in 0..8 {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                changed |= register_ref(instr, &mut refs);
            }
        }
        if !changed {
            break;
        }
    }
    refs
}

fn register_ref(instr: &MirInstr, refs: &mut HashMap<MirVReg, FunctionId>) -> bool {
    match instr {
        MirInstr::FuncAddr { dest, function } => refs.insert(*dest, *function).is_none(),
        MirInstr::Copy { dest, source } => {
            let Some(function) = refs.get(source).copied() else {
                return false;
            };
            refs.insert(*dest, function).is_none()
        }
        MirInstr::Select {
            dest,
            then_value,
            else_value,
            ..
        } => {
            let first = refs.get(then_value).copied();
            let second = refs.get(else_value).copied();
            match (first, second) {
                (Some(a), Some(b)) if a == b => refs.insert(*dest, a).is_none(),
                _ => false,
            }
        }
        _ => false,
    }
}

pub fn call_builtin(
    instr: &MirInstr,
    refs: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Option<BuiltinFunction> {
    let MirInstr::Call { callee, .. } = instr else {
        return None;
    };
    let id = refs.get(callee)?;
    builtins.get(id).copied()
}
