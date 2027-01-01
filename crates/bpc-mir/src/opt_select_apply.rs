use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_select_scan::written_dest;
use crate::opt_select_view::Diamond;
use bpc_typecheck::Ty;
use std::collections::HashMap;

pub fn apply_diamond(function: &mut MirFunction, plan: Diamond) {
    let condition_ty = function
        .vregs
        .get(plan.condition.index())
        .map_or(Ty::Bool, |info| info.ty.clone());
    let snapshot = plan
        .snap_condition
        .then(|| alloc_vreg(function, condition_ty));
    let mut then_map = HashMap::new();
    let then_instrs = rename_branch(function, plan.then_instrs, &mut then_map);
    let mut else_map = HashMap::new();
    let else_instrs = rename_branch(function, plan.else_instrs, &mut else_map);
    let condition = snapshot.unwrap_or(plan.condition);
    let mut selects = Vec::with_capacity(plan.destinations.len());
    for dest in plan.destinations {
        let then_value = then_map.get(&dest).copied().unwrap_or(dest);
        let else_value = else_map.get(&dest).copied().unwrap_or(dest);
        selects.push(MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        });
    }
    let Some(head) = function.blocks.get_mut(plan.head) else {
        return;
    };
    if let Some(snapshot) = snapshot {
        head.instrs.push(MirInstr::Copy {
            dest: snapshot,
            source: plan.condition,
        });
    }
    head.instrs.extend(then_instrs);
    head.instrs.extend(else_instrs);
    head.instrs.extend(selects);
    head.terminator = Some(MirTerminator::Goto(MirBlockId::new(plan.merge)));
}

pub fn rename_branch(
    function: &mut MirFunction,
    instrs: Vec<MirInstr>,
    map: &mut HashMap<MirVReg, MirVReg>,
) -> Vec<MirInstr> {
    let mut renamed = Vec::with_capacity(instrs.len());
    for mut instr in instrs {
        remap_reads(&mut instr, map);
        let Some(old_dest) = written_dest(&instr) else {
            renamed.push(instr);
            continue;
        };
        let ty = function
            .vregs
            .get(old_dest.index())
            .map_or(Ty::Any, |info| info.ty.clone());
        let fresh = alloc_vreg(function, ty);
        map.insert(old_dest, fresh);
        if let Some(slot) = last_dest_slot(&mut instr) {
            *slot = fresh;
        }
        renamed.push(instr);
    }
    renamed
}

pub fn alloc_vreg(function: &mut MirFunction, ty: Ty) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty,
        unique: false,
        disjoint: false,
    });
    id
}

fn remap(reg: &mut MirVReg, map: &HashMap<MirVReg, MirVReg>) {
    if let Some(replacement) = map.get(reg) {
        *reg = *replacement;
    }
}

fn remap_reads(instr: &mut MirInstr, map: &HashMap<MirVReg, MirVReg>) {
    match instr {
        MirInstr::Copy { source, .. } => remap(source, map),
        MirInstr::Binary { left, right, .. } => {
            remap(left, map);
            remap(right, map);
        }
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => remap(operand, map),
        MirInstr::Offset { base, .. } => remap(base, map),
        MirInstr::Index { base, index, .. } => {
            remap(base, map);
            remap(index, map);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            remap(condition, map);
            remap(then_value, map);
            remap(else_value, map);
        }
        _ => {}
    }
}

fn last_dest_slot(instr: &mut MirInstr) -> Option<&mut MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Select { dest, .. } => Some(dest),
        _ => None,
    }
}
