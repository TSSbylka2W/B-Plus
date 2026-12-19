use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr};
use bpc_hir::GlobalId;
use bpc_typecheck::Ty;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Base {
    Slot(MirSlotId),
    Global(GlobalId),
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct AddrKey {
    base: Base,
    disp: i64,
}

#[derive(Clone)]
struct Cached {
    value: MirVReg,
    ty: Ty,
}

pub fn forward_memory(function: &mut MirFunction) {
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    for block in &mut function.blocks {
        let mut addrs: HashMap<MirVReg, AddrKey> = HashMap::new();
        let mut cache: HashMap<AddrKey, Cached> = HashMap::new();
        let mut kept = Vec::with_capacity(block.instrs.len());
        for instr in block.instrs.drain(..) {
            let rewritten = rewrite_instr(instr, &types, &mut addrs, &mut cache);
            if let Some(dest) = crate::opt::defined_vreg(&rewritten) {
                cache.retain(|_, cached| cached.value != dest);
            }
            kept.push(rewritten);
        }
        block.instrs = kept;
    }
}

fn rewrite_instr(
    instr: MirInstr,
    types: &[Ty],
    addrs: &mut HashMap<MirVReg, AddrKey>,
    cache: &mut HashMap<AddrKey, Cached>,
) -> MirInstr {
    match instr {
        MirInstr::SlotAddr { dest, slot } => {
            addrs.insert(
                dest,
                AddrKey {
                    base: Base::Slot(slot),
                    disp: 0,
                },
            );
            MirInstr::SlotAddr { dest, slot }
        }
        MirInstr::GlobalAddr { dest, global } => {
            addrs.insert(
                dest,
                AddrKey {
                    base: Base::Global(global),
                    disp: 0,
                },
            );
            MirInstr::GlobalAddr { dest, global }
        }
        MirInstr::Offset { dest, base, bytes } => {
            if let Some(key) = addrs.get(&base).copied()
                && let Some(disp) = key.disp.checked_add(bytes)
            {
                addrs.insert(
                    dest,
                    AddrKey {
                        base: key.base,
                        disp,
                    },
                );
            } else {
                addrs.remove(&dest);
            }
            MirInstr::Offset { dest, base, bytes }
        }
        MirInstr::Copy { dest, source } => {
            if let Some(key) = addrs.get(&source).copied() {
                addrs.insert(dest, key);
            } else {
                addrs.remove(&dest);
            }
            MirInstr::Copy { dest, source }
        }
        other => rewrite_memory(other, types, addrs, cache),
    }
}

fn rewrite_memory(
    instr: MirInstr,
    types: &[Ty],
    addrs: &mut HashMap<MirVReg, AddrKey>,
    cache: &mut HashMap<AddrKey, Cached>,
) -> MirInstr {
    match instr {
        MirInstr::Load { dest, address, ty } => {
            rewrite_load(dest, address, ty, types, addrs, cache)
        }
        MirInstr::Store { address, value, ty } => {
            let Some(key) = addrs.get(&address).copied() else {
                cache.clear();
                return MirInstr::Store { address, value, ty };
            };
            cache.retain(|other, _| other.base != key.base);
            cache.insert(
                key,
                Cached {
                    value,
                    ty: ty.clone(),
                },
            );
            MirInstr::Store { address, value, ty }
        }
        other => rewrite_effect(other, addrs, cache),
    }
}

fn rewrite_load(
    dest: MirVReg,
    address: MirVReg,
    ty: Ty,
    types: &[Ty],
    addrs: &mut HashMap<MirVReg, AddrKey>,
    cache: &mut HashMap<AddrKey, Cached>,
) -> MirInstr {
    let Some(key) = addrs.get(&address).copied() else {
        addrs.remove(&dest);
        return MirInstr::Load { dest, address, ty };
    };
    addrs.remove(&dest);
    if let Some(cached) = cache.get(&key)
        && cached.ty == ty
        && types.get(dest.index()) == types.get(cached.value.index())
    {
        let source = cached.value;
        return MirInstr::Copy { dest, source };
    }
    cache.insert(
        key,
        Cached {
            value: dest,
            ty: ty.clone(),
        },
    );
    MirInstr::Load { dest, address, ty }
}

fn rewrite_effect(
    instr: MirInstr,
    addrs: &mut HashMap<MirVReg, AddrKey>,
    cache: &mut HashMap<AddrKey, Cached>,
) -> MirInstr {
    match instr {
        MirInstr::LoadBe {
            dest,
            address,
            kind,
        } => {
            if let Some(key) = addrs.get(&address).copied() {
                cache.retain(|other, _| other.base != key.base);
            } else {
                cache.clear();
            }
            MirInstr::LoadBe {
                dest,
                address,
                kind,
            }
        }
        MirInstr::StoreBe {
            address,
            value,
            kind,
        } => {
            if let Some(key) = addrs.get(&address).copied() {
                cache.retain(|other, _| other.base != key.base);
            } else {
                cache.clear();
            }
            MirInstr::StoreBe {
                address,
                value,
                kind,
            }
        }
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => {
            invalidate_address(dest, addrs, cache);
            invalidate_address(source, addrs, cache);
            addrs.remove(&dest);
            MirInstr::MemCopy {
                dest,
                source,
                bytes,
            }
        }
        MirInstr::Zero { address, bytes } => {
            invalidate_address(address, addrs, cache);
            MirInstr::Zero { address, bytes }
        }
        MirInstr::Call {
            dest,
            callee,
            args,
            sret,
        } => {
            cache.clear();
            if let Some(dest) = dest {
                addrs.remove(&dest);
            }
            MirInstr::Call {
                dest,
                callee,
                args,
                sret,
            }
        }
        MirInstr::BoundsCheck { index, length } => MirInstr::BoundsCheck { index, length },
        other => {
            if let Some(dest) = crate::opt::defined_vreg(&other) {
                addrs.remove(&dest);
            }
            other
        }
    }
}

fn invalidate_address(
    address: MirVReg,
    addrs: &HashMap<MirVReg, AddrKey>,
    cache: &mut HashMap<AddrKey, Cached>,
) {
    if let Some(key) = addrs.get(&address).copied() {
        cache.retain(|other, _| other.base != key.base);
    } else {
        cache.clear();
    }
}
