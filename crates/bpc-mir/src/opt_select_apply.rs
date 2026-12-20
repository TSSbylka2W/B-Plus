use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_select_scan::written_dest;
use crate::opt_select_view::Diamond;
use bpc_typecheck::Ty;

pub fn apply_diamond(function: &mut MirFunction, plan: Diamond) {
    let dest_ty = function
        .vregs
        .get(plan.dest.index())
        .map_or(Ty::Any, |info| info.ty.clone());
    let condition_ty = function
        .vregs
        .get(plan.condition.index())
        .map_or(Ty::Bool, |info| info.ty.clone());
    let then_writes_dest = plan
        .then_instrs
        .last()
        .and_then(written_dest)
        .is_some_and(|reg| reg == plan.dest);
    let else_writes_dest = plan
        .else_instrs
        .last()
        .and_then(written_dest)
        .is_some_and(|reg| reg == plan.dest);
    let then_fresh = then_writes_dest.then(|| alloc_vreg(function, dest_ty.clone()));
    let else_fresh = else_writes_dest.then(|| alloc_vreg(function, dest_ty.clone()));
    let snapshot = plan
        .snap_condition
        .then(|| alloc_vreg(function, condition_ty));
    let then_operand = then_fresh.unwrap_or(plan.dest);
    let else_operand = else_fresh.unwrap_or(plan.dest);
    let condition_operand = snapshot.unwrap_or(plan.condition);
    let then_instrs = rename_last(plan.then_instrs, plan.dest, then_operand);
    let else_instrs = rename_last(plan.else_instrs, plan.dest, else_operand);
    let Some(head) = function.blocks.get_mut(plan.head) else {
        return;
    };
    if snapshot.is_some() {
        head.instrs.push(MirInstr::Copy {
            dest: condition_operand,
            source: plan.condition,
        });
    }
    head.instrs.extend(then_instrs);
    head.instrs.extend(else_instrs);
    head.instrs.push(MirInstr::Select {
        dest: plan.dest,
        condition: condition_operand,
        then_value: then_operand,
        else_value: else_operand,
    });
    head.terminator = Some(MirTerminator::Goto(MirBlockId::new(plan.merge)));
}

fn alloc_vreg(function: &mut MirFunction, ty: Ty) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo { ty });
    id
}

fn rename_last(instrs: Vec<MirInstr>, dest: MirVReg, fresh: MirVReg) -> Vec<MirInstr> {
    let mut instrs = instrs;
    if let Some(last) = instrs.last_mut()
        && written_dest(last) == Some(dest)
        && let Some(slot) = last_dest_slot(last)
    {
        *slot = fresh;
    }
    instrs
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
