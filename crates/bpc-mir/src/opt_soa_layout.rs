use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirVRegInfo};
use crate::opt_dom::Dominators;
use crate::opt_memory_pack_addr::single_consts;
use crate::opt_soa_addr::AddrFacts;
use crate::opt_soa_init::analyze_slot;
use crate::opt_soa_model::Rewrite;
use crate::opt_string_cfg::{instr_uses, term_uses};
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

pub fn optimize_soa_layout(function: &mut MirFunction) -> bool {
    let facts = AddrFacts::build(function);
    if facts.addrs.is_empty() {
        return false;
    }
    let used = used_regs(function);
    let consts = single_consts(function);
    let dom = Dominators::compute(function);
    let mut rewrites: HashMap<(usize, usize), Rewrite> = HashMap::new();
    let mut planned = false;
    for index in 0..function.slots.len() {
        let slot = MirSlotId::new(index);
        let Some(plan) = analyze_slot(function, &facts, slot, &used, &consts, &dom) else {
            continue;
        };
        planned = true;
        for (block, position, rewrite) in plan.rewrites {
            rewrites.insert((block, position), rewrite);
        }
    }
    if !planned {
        return false;
    }
    let mut changed = false;
    for block in 0..function.blocks.len() {
        let instrs = std::mem::take(&mut function.blocks[block].instrs);
        let mut output = Vec::with_capacity(instrs.len());
        for (index, mut instr) in instrs.into_iter().enumerate() {
            if let Some(rewrite) = rewrites.remove(&(block, index)) {
                changed = true;
                apply_rewrite(function, &mut output, &mut instr, &rewrite);
            }
            output.push(instr);
        }
        function.blocks[block].instrs = output;
    }
    changed
}

fn used_regs(function: &MirFunction) -> Vec<bool> {
    let mut used = vec![false; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            for reg in instr_uses(instr) {
                mark_used(&mut used, reg);
            }
        }
        for reg in term_uses(block.terminator.as_ref()) {
            mark_used(&mut used, reg);
        }
    }
    used
}

fn mark_used(used: &mut [bool], reg: MirVReg) {
    if let Some(slot) = used.get_mut(reg.index()) {
        *slot = true;
    }
}

fn fresh_address(function: &mut MirFunction) -> MirVReg {
    let reg = MirVReg::new(function.vregs.len());
    function
        .vregs
        .push(MirVRegInfo::plain(Ty::Int(IntKind::U64)));
    reg
}

fn apply_rewrite(
    function: &mut MirFunction,
    output: &mut Vec<MirInstr>,
    instr: &mut MirInstr,
    rewrite: &Rewrite,
) {
    let address = match rewrite {
        Rewrite::Dynamic { base, index, field } => {
            let dest = fresh_address(function);
            output.push(MirInstr::Index {
                dest,
                base: *base,
                index: *index,
                scale: field.scale,
            });
            if field.array_offset == 0 {
                dest
            } else {
                let offset_dest = fresh_address(function);
                let bytes = i64::try_from(field.array_offset).unwrap_or(i64::MAX);
                output.push(MirInstr::Offset {
                    dest: offset_dest,
                    base: dest,
                    bytes,
                });
                offset_dest
            }
        }
        Rewrite::Constant { base, offset } => {
            if *offset == 0 {
                *base
            } else {
                let dest = fresh_address(function);
                let bytes = i64::try_from(*offset).unwrap_or(i64::MAX);
                output.push(MirInstr::Offset {
                    dest,
                    base: *base,
                    bytes,
                });
                dest
            }
        }
    };
    set_address(instr, address);
}

fn set_address(instr: &mut MirInstr, address: MirVReg) {
    match instr {
        MirInstr::Load { address: slot, .. }
        | MirInstr::Store { address: slot, .. }
        | MirInstr::LoadBe { address: slot, .. }
        | MirInstr::StoreBe { address: slot, .. }
        | MirInstr::Prefetch { address: slot, .. } => *slot = address,
        _ => {}
    }
}
