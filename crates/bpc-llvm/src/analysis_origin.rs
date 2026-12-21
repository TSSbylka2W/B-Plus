use crate::analysis::compute_callees;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirFunction, MirInstr, MirProgram, MirVReg};
use bpc_typecheck::Ty;
use std::collections::HashMap;

fn is_address_type(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::String | Ty::Null | Ty::Fn { .. }
    )
}

fn is_word_int(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(kind) if kind.bits() == 64)
}

fn cast_preserves_address(source: &Ty, target: &Ty) -> bool {
    (is_address_type(source) || is_word_int(source))
        && (is_address_type(target) || is_word_int(target))
}

#[derive(Clone, Copy)]
pub struct OriginInfo {
    pub shared: bool,
}

pub fn compute_origins(
    program: &MirProgram,
    function: &MirFunction,
    def_count: &[usize],
) -> (Vec<OriginInfo>, Vec<Option<usize>>) {
    let callees = compute_callees(function);
    let count = function.vregs.len();
    let mut origins: Vec<OriginInfo> = (0..function.slots.len())
        .map(|_| OriginInfo { shared: false })
        .collect();
    let mut origin: Vec<Option<usize>> = vec![None; count];
    seed_slots(function, def_count, &mut origin);
    seed_parameters(function, def_count, &mut origins, &mut origin);
    seed_allocations(
        program,
        function,
        def_count,
        &callees,
        &mut origins,
        &mut origin,
    );
    propagate(function, def_count, &mut origin);
    (origins, origin)
}

fn seed_slots(function: &MirFunction, def_count: &[usize], origin: &mut [Option<usize>]) {
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::SlotAddr { dest, slot } = instr
                && def_count.get(dest.index()).copied().unwrap_or(0) == 1
            {
                origin[dest.index()] = Some(slot.index());
            }
        }
    }
}

fn seed_parameters(
    function: &MirFunction,
    def_count: &[usize],
    origins: &mut Vec<OriginInfo>,
    origin: &mut [Option<usize>],
) {
    for param in &function.params {
        if def_count.get(param.index()).copied().unwrap_or(0) != 0 {
            continue;
        }
        let Some(info) = function.vregs.get(param.index()) else {
            continue;
        };
        let shared = match info.ty {
            Ty::Ref(_) => true,
            Ty::MutRef(_) => false,
            _ => continue,
        };
        let id = origins.len();
        origins.push(OriginInfo { shared });
        origin[param.index()] = Some(id);
    }
    if let Some(sret) = function.sret
        && def_count.get(sret.index()).copied().unwrap_or(0) == 0
        && origin.get(sret.index()).copied().flatten().is_none()
    {
        let id = origins.len();
        origins.push(OriginInfo { shared: false });
        origin[sret.index()] = Some(id);
    }
}

fn seed_allocations(
    program: &MirProgram,
    function: &MirFunction,
    def_count: &[usize],
    callees: &[Option<FunctionId>],
    origins: &mut Vec<OriginInfo>,
    origin: &mut [Option<usize>],
) {
    let builtins: HashMap<FunctionId, BuiltinFunction> = program.builtins.iter().copied().collect();
    for block in &function.blocks {
        for instr in &block.instrs {
            let MirInstr::Call {
                dest: Some(dest),
                callee,
                ..
            } = instr
            else {
                continue;
            };
            if def_count.get(dest.index()).copied().unwrap_or(0) != 1
                || origin[dest.index()].is_some()
            {
                continue;
            }
            let target = callees.get(callee.index()).copied().flatten();
            let fresh = target
                .and_then(|id| builtins.get(&id).copied())
                .is_some_and(is_fresh_allocation);
            if fresh {
                let id = origins.len();
                origins.push(OriginInfo { shared: false });
                origin[dest.index()] = Some(id);
            }
        }
    }
}

fn is_fresh_allocation(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::MemAlloc | BuiltinFunction::MemAllocZeroed
    )
}

fn propagate(function: &MirFunction, def_count: &[usize], origin: &mut [Option<usize>]) {
    for _ in 0..64 {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                let Some((dest, id)) = candidate(instr, function, origin) else {
                    continue;
                };
                let Some(slot) = origin.get_mut(dest.index()) else {
                    continue;
                };
                if def_count.get(dest.index()).copied().unwrap_or(0) == 1 && slot.is_none() {
                    *slot = Some(id);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn candidate(
    instr: &MirInstr,
    function: &MirFunction,
    origin: &[Option<usize>],
) -> Option<(MirVReg, usize)> {
    match instr {
        MirInstr::Copy { dest, source } => {
            let id = origin.get(source.index()).copied().flatten()?;
            Some((*dest, id))
        }
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => {
            let source = &function.vregs.get(operand.index())?.ty;
            let id = origin.get(operand.index()).copied().flatten()?;
            cast_preserves_address(source, target).then_some((*dest, id))
        }
        MirInstr::Offset { dest, base, .. } | MirInstr::Index { dest, base, .. } => {
            let id = origin.get(base.index()).copied().flatten()?;
            Some((*dest, id))
        }
        MirInstr::Select {
            dest,
            then_value,
            else_value,
            ..
        } => {
            let left = origin.get(then_value.index()).copied().flatten()?;
            let right = origin.get(else_value.index()).copied().flatten()?;
            (left == right).then_some((*dest, left))
        }
        _ => None,
    }
}
