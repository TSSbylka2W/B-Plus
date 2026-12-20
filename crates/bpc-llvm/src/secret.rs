use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirFunction, MirInstr, MirProgram};
use std::collections::{HashMap, HashSet};

pub fn secret_functions(program: &MirProgram) -> HashSet<FunctionId> {
    let builtins: HashMap<FunctionId, BuiltinFunction> = program
        .builtins
        .iter()
        .map(|(id, kind)| (*id, *kind))
        .collect();
    let references: HashMap<FunctionId, HashSet<FunctionId>> = program
        .functions
        .iter()
        .map(|function| (function.id, referenced_functions(function)))
        .collect();
    let mut secret: HashSet<FunctionId> = program
        .functions
        .iter()
        .filter(|function| function.secret)
        .map(|function| function.id)
        .collect();
    loop {
        let mut changed = false;
        for function in &program.functions {
            if secret.contains(&function.id) {
                continue;
            }
            let Some(targets) = references.get(&function.id) else {
                continue;
            };
            let touches_secret = targets.iter().any(|target| {
                secret.contains(target)
                    || builtins
                        .get(target)
                        .is_some_and(|kind| is_secret_builtin(*kind))
            });
            if touches_secret && secret.insert(function.id) {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    secret
}

fn referenced_functions(function: &MirFunction) -> HashSet<FunctionId> {
    let mut found = HashSet::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::FuncAddr { function, .. } = instr {
                found.insert(*function);
            }
        }
    }
    found
}

pub fn is_secret_builtin(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::MemMarkSecret
            | BuiltinFunction::MemFreeSecret
            | BuiltinFunction::MemConstEq
    )
}
