use super::{
    BodyScan, CopyLoop, HashMap, IntKind, MirBlockId, MirFunction, MirInstr, MirTerminator,
    MirVReg, Ty, instr_uses,
};
pub fn scan_body(instrs: &[MirInstr], index: MirVReg) -> Option<BodyScan> {
    let mut load: Option<(MirVReg, MirVReg)> = None;
    let mut store: Option<(MirVReg, MirVReg)> = None;
    let mut bases: HashMap<MirVReg, MirVReg> = HashMap::new();
    for instr in instrs {
        match instr {
            MirInstr::SlotAddr { .. } | MirInstr::Copy { .. } | MirInstr::Cast { .. } => {}
            MirInstr::Index {
                dest,
                base,
                index: idx,
                scale,
            } => {
                if *idx != index || *scale != 1 {
                    return None;
                }
                bases.insert(*dest, *base);
            }
            MirInstr::Load { dest, address, ty } => {
                if load.is_some() || *ty != Ty::Int(IntKind::U8) {
                    return None;
                }
                load = Some((*dest, *address));
            }
            MirInstr::Store { address, value, ty } => {
                if store.is_some() || *ty != Ty::Int(IntKind::U8) {
                    return None;
                }
                store = Some((*address, *value));
            }
            _ => return None,
        }
    }
    let (load_dest, load_addr) = load?;
    let (store_addr, store_value) = store?;
    for instr in instrs {
        if matches!(instr, MirInstr::Store { value, .. } if *value == load_dest) {
            continue;
        }
        if instr_uses(instr).contains(&load_dest) {
            return None;
        }
    }
    Some(BodyScan {
        load_dest,
        load_addr,
        store_addr,
        store_value,
        bases,
    })
}

pub fn apply(function: &mut MirFunction, plan: &CopyLoop) {
    let header = &mut function.blocks[plan.header];
    let keep = header.instrs.len().saturating_sub(2);
    header.instrs.truncate(keep);
    header.instrs.extend(plan.hoist.iter().cloned());
    header.instrs.push(MirInstr::MemCopy {
        dest: plan.dest,
        source: plan.source,
        bytes: plan.bytes,
    });
    header.terminator = Some(MirTerminator::Goto(MirBlockId::new(plan.exit)));
}
