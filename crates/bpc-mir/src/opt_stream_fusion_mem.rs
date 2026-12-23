use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr};
use crate::opt_stream_fusion_ops::instr_dest;
use bpc_hir::GlobalId;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Root {
    Slot(MirSlotId),
    Global(GlobalId),
}

#[derive(Clone, Copy)]
struct Addr {
    root: Root,
    base: i128,
    coeff: i128,
}

#[derive(Clone, Copy)]
struct Access {
    root: Root,
    base: i128,
    coeff: i128,
    size: i128,
    write: bool,
}

pub fn bodies_independent(
    function: &MirFunction,
    first: usize,
    first_index: MirVReg,
    second: usize,
    second_index: MirVReg,
) -> bool {
    let Some(first_accesses) = analyze_body(function, first, first_index) else {
        return false;
    };
    let Some(second_accesses) = analyze_body(function, second, second_index) else {
        return false;
    };
    for first in &first_accesses {
        for second in &second_accesses {
            if conflicts(first, second) {
                return false;
            }
        }
    }
    true
}

fn analyze_body(function: &MirFunction, block: usize, loop_index: MirVReg) -> Option<Vec<Access>> {
    let block = function.blocks.get(block)?;
    let mut addrs: HashMap<MirVReg, Addr> = HashMap::new();
    let mut aliases: HashMap<MirVReg, MirVReg> = HashMap::new();
    let mut accesses = Vec::new();
    for instr in &block.instrs {
        collect_access(instr, loop_index, &mut addrs, &mut aliases, &mut accesses)?;
    }
    Some(accesses)
}

fn collect_access(
    instr: &MirInstr,
    loop_index: MirVReg,
    addrs: &mut HashMap<MirVReg, Addr>,
    aliases: &mut HashMap<MirVReg, MirVReg>,
    accesses: &mut Vec<Access>,
) -> Option<()> {
    match instr {
        MirInstr::SlotAddr { dest, slot } => {
            forget(addrs, aliases, *dest);
            let addr = Addr {
                root: Root::Slot(*slot),
                base: 0,
                coeff: 0,
            };
            addrs.insert(*dest, addr);
        }
        MirInstr::GlobalAddr { dest, global } => {
            forget(addrs, aliases, *dest);
            let addr = Addr {
                root: Root::Global(*global),
                base: 0,
                coeff: 0,
            };
            addrs.insert(*dest, addr);
        }
        MirInstr::Copy { dest, source } => {
            let copied = addrs.get(source).copied();
            set_addr(addrs, *dest, copied);
            aliases.insert(*dest, *source);
        }
        MirInstr::Offset { dest, base, bytes } => {
            let offset = addrs.get(base).copied().map(|addr| Addr {
                base: addr.base + i128::from(*bytes),
                ..addr
            });
            set_addr(addrs, *dest, offset);
            aliases.remove(dest);
        }
        MirInstr::Index {
            dest,
            base,
            index,
            scale,
        } => {
            let indexed = addrs.get(base).copied().and_then(|addr| {
                resolves_to_index(aliases, *index, loop_index).then_some(Addr {
                    coeff: addr.coeff + i128::from(*scale),
                    ..addr
                })
            });
            set_addr(addrs, *dest, indexed);
            aliases.remove(dest);
        }
        other => collect_memory(other, addrs, accesses)?,
    }
    let exempt = matches!(
        instr,
        MirInstr::SlotAddr { .. }
            | MirInstr::GlobalAddr { .. }
            | MirInstr::Copy { .. }
            | MirInstr::Offset { .. }
            | MirInstr::Index { .. }
    );
    if !exempt && let Some(dest) = instr_dest(instr) {
        forget(addrs, aliases, dest);
    }
    Some(())
}

fn collect_memory(
    instr: &MirInstr,
    addrs: &HashMap<MirVReg, Addr>,
    accesses: &mut Vec<Access>,
) -> Option<()> {
    match instr {
        MirInstr::Load { address, ty, .. } => {
            let size = ty.scalar_size()?;
            push_access(addrs, accesses, *address, i128::from(size), false)?;
        }
        MirInstr::Store { address, ty, .. } => {
            let size = ty.scalar_size()?;
            push_access(addrs, accesses, *address, i128::from(size), true)?;
        }
        MirInstr::LoadBe { address, kind, .. } => {
            push_access(addrs, accesses, *address, i128::from(kind.size()), false)?;
        }
        MirInstr::StoreBe { address, kind, .. } => {
            push_access(addrs, accesses, *address, i128::from(kind.size()), true)?;
        }
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => {
            let size = i128::from(*bytes);
            push_access(addrs, accesses, *source, size, false)?;
            push_access(addrs, accesses, *dest, size, true)?;
        }
        MirInstr::Zero { address, bytes } => {
            push_access(addrs, accesses, *address, i128::from(*bytes), true)?;
        }
        MirInstr::Call { .. }
        | MirInstr::VectorBinary { .. }
        | MirInstr::VectorSimd { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::VectorCompare { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => return None,
        _ => {}
    }
    Some(())
}

fn forget(
    addrs: &mut HashMap<MirVReg, Addr>,
    aliases: &mut HashMap<MirVReg, MirVReg>,
    dest: MirVReg,
) {
    addrs.remove(&dest);
    aliases.remove(&dest);
}

fn set_addr(addrs: &mut HashMap<MirVReg, Addr>, dest: MirVReg, value: Option<Addr>) {
    if let Some(addr) = value {
        addrs.insert(dest, addr);
    } else {
        addrs.remove(&dest);
    }
}

fn resolves_to_index(
    aliases: &HashMap<MirVReg, MirVReg>,
    reg: MirVReg,
    loop_index: MirVReg,
) -> bool {
    let mut current = reg;
    for _ in 0..16 {
        if current == loop_index {
            return true;
        }
        match aliases.get(&current) {
            Some(next) if *next != current => current = *next,
            _ => return false,
        }
    }
    false
}

fn push_access(
    addrs: &HashMap<MirVReg, Addr>,
    accesses: &mut Vec<Access>,
    address: MirVReg,
    size: i128,
    write: bool,
) -> Option<()> {
    let addr = addrs.get(&address).copied()?;
    accesses.push(Access {
        root: addr.root,
        base: addr.base,
        coeff: addr.coeff,
        size,
        write,
    });
    Some(())
}

fn conflicts(first: &Access, second: &Access) -> bool {
    if !first.write && !second.write {
        return false;
    }
    if first.root != second.root {
        return false;
    }
    if first.coeff == 0 && second.coeff == 0 {
        return overlap(first.base, first.size, second.base, second.size);
    }
    if first.coeff != second.coeff {
        return true;
    }
    if first.coeff > 0 {
        return first.base + first.coeff < second.base + second.size;
    }
    first.base + first.coeff + first.size > second.base
}

fn overlap(first_base: i128, first_size: i128, second_base: i128, second_size: i128) -> bool {
    first_size > 0
        && second_size > 0
        && first_base < second_base + second_size
        && second_base < first_base + first_size
}
