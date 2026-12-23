use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr};
use crate::opt_dom::Dominators;
use crate::opt_soa_addr::{Addr, AddrFacts};
use crate::opt_soa_fields::{infer_layout, scalar_width};
use crate::opt_soa_model::{Prologue, Rewrite, SlotLayout, SoaPlan};
use crate::opt_soa_scan::scan_slot;
use crate::opt_soa_zero::validate_prologue;
use std::collections::HashMap;

pub fn analyze_slot(
    function: &MirFunction,
    facts: &AddrFacts,
    slot: MirSlotId,
    used: &[bool],
    consts: &HashMap<MirVReg, i64>,
    dom: &Dominators,
) -> Option<SoaPlan> {
    let layout = infer_layout(function, facts, slot)?;
    let info = scan_slot(function, facts, &layout, used)?;
    let prologue = validate_prologue(function, facts, &layout, &info, used, consts, dom)?.region();
    let rewrites = build_rewrites(function, facts, &layout, prologue, used)?;
    Some(SoaPlan { rewrites })
}

fn in_prefix(prologue: Option<Prologue>, block: usize, index: usize) -> bool {
    prologue.is_some_and(|value| value.block == block && index <= value.prefix_end)
}

fn access(instr: &MirInstr) -> Option<(MirVReg, Option<u64>)> {
    match instr {
        MirInstr::Load { address, ty, .. } | MirInstr::Store { address, ty, .. } => {
            Some((*address, scalar_width(ty)))
        }
        MirInstr::LoadBe { address, kind, .. } | MirInstr::StoreBe { address, kind, .. } => {
            Some((*address, Some(kind.size())))
        }
        MirInstr::Prefetch { address, .. } => Some((*address, None)),
        _ => None,
    }
}

fn dead_load(instr: &MirInstr, used: &[bool]) -> bool {
    match instr {
        MirInstr::Load { dest, .. } | MirInstr::LoadBe { dest, .. } => {
            !used.get(dest.index()).copied().unwrap_or(true)
        }
        _ => false,
    }
}

fn dynamic_rewrite(layout: &SlotLayout, addr: Addr, width: Option<u64>) -> Option<Rewrite> {
    if addr.offset != 0 || addr.tail < 0 {
        return None;
    }
    let tail = u64::try_from(addr.tail).ok()?;
    let field = if let Some(width) = width {
        let field = layout.field_at(tail)?;
        if field.size != width {
            return None;
        }
        field
    } else {
        if tail >= layout.elem_size {
            return None;
        }
        match layout.field_at(tail) {
            Some(field) => field,
            None if tail == 0 => layout.fields.first()?,
            None => return None,
        }
    };
    let index = addr.index?;
    Some(Rewrite::Dynamic {
        base: addr.base_reg,
        index: index.reg,
        field: *field,
    })
}

fn constant_rewrite(layout: &SlotLayout, addr: Addr, width: u64) -> Option<Rewrite> {
    if addr.offset < 0 {
        return None;
    }
    let offset = u64::try_from(addr.offset).ok()?;
    let (field, record) = layout.constant_field(offset, width)?;
    let new_offset = field
        .array_offset
        .checked_add(record.checked_mul(field.size)?)?;
    Some(Rewrite::Constant {
        base: addr.base_reg,
        offset: new_offset,
    })
}

enum Action {
    Skip,
    Apply(Rewrite),
}

fn rewrite_instr(
    facts: &AddrFacts,
    layout: &SlotLayout,
    used: &[bool],
    instr: &MirInstr,
) -> Option<Action> {
    let Some((address, width)) = access(instr) else {
        return Some(Action::Skip);
    };
    let Some(addr) = facts.resolve(address) else {
        return Some(Action::Skip);
    };
    if addr.slot != layout.slot {
        return Some(Action::Skip);
    }
    if matches!(instr, MirInstr::Prefetch { .. }) {
        if addr.index.is_none() {
            return Some(Action::Skip);
        }
        return dynamic_rewrite(layout, addr, None).map(Action::Apply);
    }
    if addr.index.is_none() && dead_load(instr, used) {
        return Some(Action::Skip);
    }
    let width = width?;
    let rewrite = match addr.index {
        Some(_) => dynamic_rewrite(layout, addr, Some(width))?,
        None => constant_rewrite(layout, addr, width)?,
    };
    Some(Action::Apply(rewrite))
}

fn build_rewrites(
    function: &MirFunction,
    facts: &AddrFacts,
    layout: &SlotLayout,
    prologue: Option<Prologue>,
    used: &[bool],
) -> Option<Vec<(usize, usize, Rewrite)>> {
    let mut rewrites = Vec::new();
    for (block, current) in function.blocks.iter().enumerate() {
        for (index, instr) in current.instrs.iter().enumerate() {
            if in_prefix(prologue, block, index) {
                continue;
            }
            let action = rewrite_instr(facts, layout, used, instr)?;
            match action {
                Action::Skip => {}
                Action::Apply(rewrite) => rewrites.push((block, index, rewrite)),
            }
        }
    }
    Some(rewrites)
}
