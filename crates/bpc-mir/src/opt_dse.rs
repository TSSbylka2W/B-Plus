use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr};
use bpc_hir::GlobalId;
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

#[derive(Clone, Copy)]
enum Effect {
    Pure,
    Store(Option<AddrKey>),
    Read(Option<AddrKey>),
    Barrier,
}

pub fn eliminate_dead_stores(function: &mut MirFunction) {
    for block in &mut function.blocks {
        let effects = collect_effects(&block.instrs);
        let mut dead = vec![false; effects.len()];
        for (position, effect) in effects.iter().enumerate() {
            let Effect::Store(Some(key)) = effect else {
                continue;
            };
            if is_overwritten(&effects, position, *key) {
                dead[position] = true;
            }
        }
        let mut index = 0;
        block.instrs.retain(|_| {
            let keep = !dead.get(index).copied().unwrap_or(false);
            index += 1;
            keep
        });
    }
}

fn is_overwritten(effects: &[Effect], position: usize, key: AddrKey) -> bool {
    for effect in effects.iter().skip(position + 1) {
        match effect {
            Effect::Pure => {}
            Effect::Store(Some(other)) if *other == key => return true,
            Effect::Store(Some(other)) if other.base != key.base => {}
            Effect::Read(Some(other)) if other.base != key.base => {}
            Effect::Store(_) | Effect::Read(_) | Effect::Barrier => return false,
        }
    }
    false
}

fn collect_effects(instrs: &[MirInstr]) -> Vec<Effect> {
    let mut addrs: HashMap<MirVReg, AddrKey> = HashMap::new();
    let mut effects = Vec::with_capacity(instrs.len());
    for instr in instrs {
        let effect = effect_of(instr, &addrs);
        track_address(instr, &mut addrs);
        effects.push(effect);
    }
    effects
}

fn track_address(instr: &MirInstr, addrs: &mut HashMap<MirVReg, AddrKey>) {
    match instr {
        MirInstr::SlotAddr { dest, slot } => {
            addrs.insert(
                *dest,
                AddrKey {
                    base: Base::Slot(*slot),
                    disp: 0,
                },
            );
        }
        MirInstr::GlobalAddr { dest, global } => {
            addrs.insert(
                *dest,
                AddrKey {
                    base: Base::Global(*global),
                    disp: 0,
                },
            );
        }
        MirInstr::Offset { dest, base, bytes } => {
            if let Some(key) = addrs.get(base).copied()
                && let Some(disp) = key.disp.checked_add(*bytes)
            {
                addrs.insert(
                    *dest,
                    AddrKey {
                        base: key.base,
                        disp,
                    },
                );
            } else {
                addrs.remove(dest);
            }
        }
        MirInstr::Copy { dest, source } => {
            if let Some(key) = addrs.get(source).copied() {
                addrs.insert(*dest, key);
            } else {
                addrs.remove(dest);
            }
        }
        other => {
            if let Some(dest) = crate::opt::defined_vreg(other) {
                addrs.remove(&dest);
            }
        }
    }
}

fn effect_of(instr: &MirInstr, addrs: &HashMap<MirVReg, AddrKey>) -> Effect {
    match instr {
        MirInstr::Store { address, .. } => Effect::Store(addrs.get(address).copied()),
        MirInstr::Load { address, .. } => Effect::Read(addrs.get(address).copied()),
        MirInstr::StoreBe { .. }
        | MirInstr::LoadBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::Zero { .. }
        | MirInstr::Call { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. }
        | MirInstr::VectorBinary { .. }
        | MirInstr::VectorSimd { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::VectorCompare { .. } => Effect::Barrier,
        _ => Effect::Pure,
    }
}
