use super::{
    HashMap, HashSet, MirFunction, MirInstr, MirTerminator, MirVReg, MirVRegInfo, Plan, Ty,
    collect_outside_mentions, def_counts, written_dest,
};
pub fn apply(function: &mut MirFunction, plan: Plan) {
    let condition_ty = function
        .vregs
        .get(plan.condition.index())
        .map_or(Ty::Bool, |info| info.ty.clone());
    let forbidden = [plan.head, plan.then_index, plan.else_index];
    let mentioned =
        collect_outside_mentions(function, &forbidden, &[plan.then_index], &[plan.else_index]);
    let mut old_dests: HashSet<MirVReg> = HashSet::new();
    for instr in plan
        .then_instrs
        .iter()
        .chain(plan.else_instrs.iter())
        .take_while(|instr| !matches!(instr, MirInstr::Store { .. }))
    {
        if let Some(dest) = written_dest(instr)
            && mentioned.contains(&dest)
        {
            old_dests.insert(dest);
        }
    }
    let snapshot = old_dests
        .contains(&plan.condition)
        .then(|| alloc_vreg(function, condition_ty));
    let counts = def_counts(function);
    let mut then_map = HashMap::new();
    let mut then_renamed = rename_branch(function, plan.then_instrs, &counts, &mut then_map);
    let mut else_map = HashMap::new();
    let mut else_renamed = rename_branch(function, plan.else_instrs, &counts, &mut else_map);
    let condition = snapshot.unwrap_or(plan.condition);
    let Some(MirInstr::Store {
        address: then_address,
        value: then_value,
        ty,
    }) = then_renamed.pop()
    else {
        return;
    };
    let Some(MirInstr::Store {
        value: else_value, ..
    }) = else_renamed.pop()
    else {
        return;
    };
    let mut ordered: Vec<MirVReg> = old_dests.into_iter().collect();
    ordered.sort_by_key(|reg| reg.index());
    let mut selects = Vec::with_capacity(ordered.len());
    let mut copies = Vec::with_capacity(ordered.len());
    for dest in ordered {
        let then_pick = then_map.get(&dest).copied().unwrap_or(dest);
        let else_pick = else_map.get(&dest).copied().unwrap_or(dest);
        let ty = function
            .vregs
            .get(dest.index())
            .map_or(Ty::Any, |info| info.ty.clone());
        let merged = alloc_vreg(function, ty);
        selects.push(MirInstr::Select {
            dest: merged,
            condition,
            then_value: then_pick,
            else_value: else_pick,
        });
        copies.push(MirInstr::Copy {
            dest,
            source: merged,
        });
    }
    let value_ty = function
        .vregs
        .get(then_value.index())
        .map_or_else(|| ty.clone(), |info| info.ty.clone());
    let merged_value = alloc_vreg(function, value_ty);
    let Some(head) = function.blocks.get_mut(plan.head) else {
        return;
    };
    if let Some(snapshot) = snapshot {
        head.instrs.push(MirInstr::Copy {
            dest: snapshot,
            source: plan.condition,
        });
    }
    head.instrs.extend(then_renamed);
    head.instrs.extend(else_renamed);
    head.instrs.extend(selects);
    head.instrs.push(MirInstr::Select {
        dest: merged_value,
        condition,
        then_value,
        else_value,
    });
    head.instrs.push(MirInstr::Store {
        address: then_address,
        value: merged_value,
        ty,
    });
    head.instrs.extend(copies);
    head.terminator = Some(MirTerminator::Goto(crate::ids::MirBlockId::new(plan.merge)));
}

pub fn rename_branch(
    function: &mut MirFunction,
    instrs: Vec<MirInstr>,
    counts: &HashMap<MirVReg, usize>,
    map: &mut HashMap<MirVReg, MirVReg>,
) -> Vec<MirInstr> {
    let mut renamed = Vec::with_capacity(instrs.len());
    for mut instr in instrs {
        remap_reads(&mut instr, map);
        let Some(old_dest) = written_dest(&instr) else {
            renamed.push(instr);
            continue;
        };
        if counts.get(&old_dest).copied().unwrap_or(0) == 1 {
            renamed.push(instr);
            continue;
        }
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

pub fn remap(reg: &mut MirVReg, map: &HashMap<MirVReg, MirVReg>) {
    if let Some(replacement) = map.get(reg) {
        *reg = *replacement;
    }
}

pub fn remap_reads(instr: &mut MirInstr, map: &HashMap<MirVReg, MirVReg>) {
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

pub fn last_dest_slot(instr: &mut MirInstr) -> Option<&mut MirVReg> {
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
