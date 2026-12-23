use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirProgram, MirTerminator};
use crate::opt_inline::resolve_functions;
use crate::opt_string_cfg::{alias_roots, instr_uses};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

fn readonly_builtin(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::Print
            | BuiltinFunction::PrintI64
            | BuiltinFunction::PrintBool
            | BuiltinFunction::Len
            | BuiltinFunction::Strlen
            | BuiltinFunction::Strcmp
            | BuiltinFunction::StrConcat
            | BuiltinFunction::I64ToString
            | BuiltinFunction::MemReadU8
            | BuiltinFunction::MemReadI64
            | BuiltinFunction::MemChecksum32
            | BuiltinFunction::MemConstEq
            | BuiltinFunction::SecretEqCt
            | BuiltinFunction::AbsI64
            | BuiltinFunction::CtzI64
            | BuiltinFunction::MinI64
            | BuiltinFunction::MaxI64
    )
}

pub fn escape_summaries(
    program: &MirProgram,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> HashMap<FunctionId, Vec<bool>> {
    let mut summaries: HashMap<FunctionId, Vec<bool>> = HashMap::new();
    for function in &program.functions {
        summaries.insert(function.id, vec![false; function.params.len()]);
    }
    loop {
        let mut changed = false;
        for function in &program.functions {
            let roots = alias_roots(function);
            let escaped = escape_roots(function, &roots, builtins, &summaries);
            let mut flags = vec![false; function.params.len()];
            for (index, param) in function.params.iter().enumerate() {
                let reg = param.index();
                let root = roots.get(reg).copied().unwrap_or(reg);
                flags[index] = escaped.get(root).copied().unwrap_or(false);
            }
            if summaries.get(&function.id) != Some(&flags) {
                summaries.insert(function.id, flags);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    summaries
}

fn mark_root(escaped: &mut [bool], roots: &[usize], reg: MirVReg) {
    let index = reg.index();
    let root = roots.get(index).copied().unwrap_or(index);
    if let Some(slot) = escaped.get_mut(root) {
        *slot = true;
    }
}

pub fn escape_roots(
    function: &MirFunction,
    roots: &[usize],
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    summaries: &HashMap<FunctionId, Vec<bool>>,
) -> Vec<bool> {
    let vars = function.vregs.len();
    let callees = resolve_functions(function);
    let mut escaped = vec![false; vars];
    for block in &function.blocks {
        if let Some(MirTerminator::Return(Some(value))) = block.terminator.as_ref() {
            mark_root(&mut escaped, roots, *value);
        }
        for instr in &block.instrs {
            match instr {
                MirInstr::Store { value, .. } | MirInstr::StoreBe { value, .. } => {
                    mark_root(&mut escaped, roots, *value);
                }
                MirInstr::MemCopy { dest, source, .. } => {
                    mark_root(&mut escaped, roots, *dest);
                    mark_root(&mut escaped, roots, *source);
                }
                MirInstr::VectorBinary { .. }
                | MirInstr::VectorSimd { .. }
                | MirInstr::VectorUnary { .. }
                | MirInstr::VectorCompare { .. }
                | MirInstr::ScanEq { .. }
                | MirInstr::ShuffleLut { .. } => {
                    for reg in instr_uses(instr) {
                        mark_root(&mut escaped, roots, reg);
                    }
                }
                MirInstr::Call {
                    callee, args, sret, ..
                } => {
                    if let Some(sret) = sret {
                        mark_root(&mut escaped, roots, *sret);
                    }
                    escape_call(
                        &mut escaped,
                        roots,
                        &callees,
                        builtins,
                        summaries,
                        *callee,
                        args,
                    );
                }
                _ => {}
            }
        }
    }
    escaped
}

fn escape_call(
    escaped: &mut [bool],
    roots: &[usize],
    callees: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    summaries: &HashMap<FunctionId, Vec<bool>>,
    callee: MirVReg,
    args: &[MirVReg],
) {
    let Some(id) = callees.get(&callee).copied() else {
        for arg in args {
            mark_root(escaped, roots, *arg);
        }
        return;
    };
    if let Some(kind) = builtins.get(&id).copied() {
        if matches!(
            kind,
            BuiltinFunction::MemFree | BuiltinFunction::MemFreeSecret
        ) {
            if let Some(arg) = args.first() {
                mark_root(escaped, roots, *arg);
            }
            return;
        }
        if readonly_builtin(kind) {
            return;
        }
        for arg in args {
            mark_root(escaped, roots, *arg);
        }
        return;
    }
    match summaries.get(&id) {
        Some(flags) => {
            for (index, arg) in args.iter().enumerate() {
                if flags.get(index).copied().unwrap_or(true) {
                    mark_root(escaped, roots, *arg);
                }
            }
        }
        None => {
            for arg in args {
                mark_root(escaped, roots, *arg);
            }
        }
    }
}
