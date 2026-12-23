use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirProgram, MirVRegInfo};
use crate::opt::defined_vreg;
use crate::opt_inline::resolve_functions;
use crate::opt_partial_eval_clone::Builder;
use bpc_hir::FunctionId;
use bpc_typecheck::Ty;
use std::collections::{HashMap, HashSet};

struct Pending {
    block: usize,
    position: usize,
    old_callee: MirVReg,
    function: FunctionId,
    args: Vec<MirVReg>,
}

struct Edit {
    block: usize,
    position: usize,
    callee: MirVReg,
    function: FunctionId,
    args: Vec<MirVReg>,
}

pub fn specialize_program(program: &mut MirProgram) -> HashSet<FunctionId> {
    let snapshot = program.functions.clone();
    let targets: HashMap<FunctionId, usize> = snapshot
        .iter()
        .enumerate()
        .map(|(index, function)| (function.id, index))
        .collect();
    let builtins: HashSet<FunctionId> = program.builtins.iter().map(|(id, _)| *id).collect();
    let mut builder = Builder::new(program);
    let mut dirty = HashSet::new();
    for caller in &mut program.functions {
        if caller.secret || builder.is_full() {
            continue;
        }
        let pending = scan_caller(caller, &snapshot, &targets, &builtins, &mut builder);
        if pending.is_empty() {
            continue;
        }
        let edits = materialize(caller, pending);
        if apply_edits(caller, edits) {
            dirty.insert(caller.id);
        }
    }
    let created = builder.finish();
    for function in &created {
        dirty.insert(function.id);
    }
    program.functions.extend(created);
    dirty
}

fn constant_values(function: &MirFunction) -> HashMap<MirVReg, MirConst> {
    let mut defs = vec![0_u32; function.vregs.len()];
    for param in &function.params {
        if let Some(slot) = defs.get_mut(param.index()) {
            *slot = slot.saturating_add(1);
        }
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = defined_vreg(instr)
                && let Some(slot) = defs.get_mut(dest.index())
            {
                *slot = slot.saturating_add(1);
            }
        }
    }
    let mut values = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::Const { dest, value } = instr
                && defs.get(dest.index()).copied() == Some(1)
            {
                values.insert(*dest, value.clone());
            }
        }
    }
    for _ in 0..8 {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                if let MirInstr::Copy { dest, source } = instr
                    && !values.contains_key(dest)
                    && defs.get(dest.index()).copied() == Some(1)
                    && let Some(value) = values.get(source).cloned()
                {
                    values.insert(*dest, value);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    values
}

fn scan_caller(
    caller: &MirFunction,
    snapshot: &[MirFunction],
    targets: &HashMap<FunctionId, usize>,
    builtins: &HashSet<FunctionId>,
    builder: &mut Builder,
) -> Vec<Pending> {
    let consts = constant_values(caller);
    let resolved = resolve_functions(caller);
    let mut pending = Vec::new();
    for (block_index, block) in caller.blocks.iter().enumerate() {
        for (position, instr) in block.instrs.iter().enumerate() {
            let MirInstr::Call { callee, args, .. } = instr else {
                continue;
            };
            let Some(id) = resolved.get(callee).copied() else {
                continue;
            };
            if builtins.contains(&id) || id == caller.id {
                continue;
            }
            let Some(target) = targets.get(&id).and_then(|index| snapshot.get(*index)) else {
                continue;
            };
            let Some(const_args) = const_arguments(caller, target, args, &consts) else {
                continue;
            };
            let Some(function) = builder.specialize(id, target, &const_args) else {
                continue;
            };
            let new_args = args
                .iter()
                .zip(&const_args)
                .filter(|(_, constant)| constant.is_none())
                .map(|(arg, _)| *arg)
                .collect();
            pending.push(Pending {
                block: block_index,
                position,
                old_callee: *callee,
                function,
                args: new_args,
            });
        }
    }
    pending
}

fn const_arguments(
    caller: &MirFunction,
    target: &MirFunction,
    args: &[MirVReg],
    consts: &HashMap<MirVReg, MirConst>,
) -> Option<Vec<Option<u64>>> {
    if target.secret || target.params.len() != args.len() {
        return None;
    }
    let mut values = Vec::with_capacity(args.len());
    let mut any = false;
    for (param, arg) in target.params.iter().zip(args) {
        let mut value = None;
        if let Some(MirConst::Int(number)) = consts.get(arg) {
            let param_ty = target.vregs.get(param.index()).map(|info| &info.ty);
            let arg_ty = caller.vregs.get(arg.index()).map(|info| &info.ty);
            if param_ty == arg_ty && param_ty.is_some_and(|ty| matches!(ty, Ty::Int(_))) {
                value = Some(*number);
            }
        }
        if value.is_some() {
            any = true;
        }
        values.push(value);
    }
    any.then_some(values)
}

fn materialize(caller: &mut MirFunction, pending: Vec<Pending>) -> Vec<Edit> {
    let mut edits = Vec::with_capacity(pending.len());
    for item in pending {
        let Some(ty) = caller
            .vregs
            .get(item.old_callee.index())
            .map(|info| info.ty.clone())
        else {
            continue;
        };
        let fresh = MirVReg::new(caller.vregs.len());
        caller.vregs.push(MirVRegInfo::plain(ty));
        edits.push(Edit {
            block: item.block,
            position: item.position,
            callee: fresh,
            function: item.function,
            args: item.args,
        });
    }
    edits
}

fn apply_edits(caller: &mut MirFunction, mut edits: Vec<Edit>) -> bool {
    let mut changed = false;
    edits.sort_by_key(|edit| (edit.block, edit.position));
    for mut edit in edits.into_iter().rev() {
        let Some(block) = caller.blocks.get_mut(edit.block) else {
            continue;
        };
        let updated = match block.instrs.get_mut(edit.position) {
            Some(MirInstr::Call { callee, args, .. }) => {
                *callee = edit.callee;
                *args = std::mem::take(&mut edit.args);
                true
            }
            _ => false,
        };
        if updated {
            block.instrs.insert(
                edit.position,
                MirInstr::FuncAddr {
                    dest: edit.callee,
                    function: edit.function,
                },
            );
            changed = true;
        }
    }
    changed
}
