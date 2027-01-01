use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirVRegInfo};
use crate::opt_telemetry::{record_applied, record_run, record_skip};
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

const PACK_WIDTH: usize = 8;
const PACK_WIDTH_I64: i64 = 8;

struct Entry {
    instr: usize,
    root: MirVReg,
    offset: i64,
    byte: u64,
    address: MirVReg,
}

struct Replacement {
    after: usize,
    address: MirVReg,
    word: u64,
}

fn byte_store(instr: &MirInstr) -> Option<(MirVReg, MirVReg)> {
    match instr {
        MirInstr::Store {
            address,
            value,
            ty: Ty::Int(IntKind::U8 | IntKind::I8),
        } => Some((*address, *value)),
        _ => None,
    }
}

fn flush_chunks(
    pending: &mut Vec<Entry>,
    replacements: &mut Vec<Replacement>,
    removed: &mut HashSet<usize>,
) {
    let mut cursor = 0_usize;
    while cursor + PACK_WIDTH <= pending.len() {
        let start = &pending[cursor];
        if start.offset.rem_euclid(PACK_WIDTH_I64) != 0 {
            cursor += 1;
            continue;
        }
        let mut word = 0_u64;
        for lane in 0..PACK_WIDTH {
            let byte = pending[cursor + lane].byte & 0xff;
            word |= byte << (lane * 8);
        }
        let after = pending[cursor + PACK_WIDTH - 1].instr;
        for lane in 0..PACK_WIDTH {
            removed.insert(pending[cursor + lane].instr);
        }
        replacements.push(Replacement {
            after,
            address: start.address,
            word,
        });
        cursor += PACK_WIDTH;
    }
    pending.clear();
}

fn resolve(
    address: MirVReg,
    roots: &HashSet<MirVReg>,
    offsets: &HashMap<MirVReg, (MirVReg, i64)>,
) -> Option<(MirVReg, i64)> {
    if let Some(found) = offsets.get(&address) {
        return Some(*found);
    }
    if roots.contains(&address) {
        return Some((address, 0));
    }
    None
}

fn plan_block(instrs: &[MirInstr]) -> (Vec<Replacement>, HashSet<usize>) {
    let mut roots: HashSet<MirVReg> = HashSet::new();
    let mut offsets: HashMap<MirVReg, (MirVReg, i64)> = HashMap::new();
    let mut consts: HashMap<MirVReg, u64> = HashMap::new();
    let mut pending: Vec<Entry> = Vec::new();
    let mut replacements: Vec<Replacement> = Vec::new();
    let mut removed: HashSet<usize> = HashSet::new();
    for (index, instr) in instrs.iter().enumerate() {
        match instr {
            MirInstr::SlotAddr { dest, .. } | MirInstr::GlobalAddr { dest, .. } => {
                roots.insert(*dest);
            }
            MirInstr::Offset { dest, base, bytes } => {
                if let Some((root, offset)) = resolve(*base, &roots, &offsets) {
                    offsets.insert(*dest, (root, offset.saturating_add(*bytes)));
                }
            }
            MirInstr::Const {
                dest,
                value: MirConst::Int(value),
            } => {
                consts.insert(*dest, *value);
            }
            _ => {
                let candidate = byte_store(instr).and_then(|(address, value)| {
                    let (root, offset) = resolve(address, &roots, &offsets)?;
                    let byte = consts.get(&value).copied()?;
                    Some(Entry {
                        instr: index,
                        root,
                        offset,
                        byte,
                        address,
                    })
                });
                let Some(entry) = candidate else {
                    flush_chunks(&mut pending, &mut replacements, &mut removed);
                    continue;
                };
                let continues = pending.last().is_some_and(|last| {
                    last.root == entry.root && last.offset.saturating_add(1) == entry.offset
                });
                if !continues {
                    flush_chunks(&mut pending, &mut replacements, &mut removed);
                }
                pending.push(entry);
            }
        }
    }
    flush_chunks(&mut pending, &mut replacements, &mut removed);
    (replacements, removed)
}

fn rebuild(
    function: &mut MirFunction,
    instrs: Vec<MirInstr>,
    replacements: &[Replacement],
    removed: &HashSet<usize>,
) -> Vec<MirInstr> {
    let mut out = Vec::with_capacity(instrs.len());
    for (index, instr) in instrs.into_iter().enumerate() {
        if !removed.contains(&index) {
            out.push(instr);
        }
        for replacement in replacements.iter().filter(|item| item.after == index) {
            let dest = MirVReg::new(function.vregs.len());
            function.vregs.push(MirVRegInfo {
                ty: Ty::Int(IntKind::U64),
                unique: false,
                disjoint: false,
            });
            out.push(MirInstr::Const {
                dest,
                value: MirConst::Int(replacement.word),
            });
            out.push(MirInstr::Store {
                address: replacement.address,
                value: dest,
                ty: Ty::Int(IntKind::U64),
            });
        }
    }
    out
}

pub fn pack_scalar_stores(function: &mut MirFunction) -> usize {
    record_run("pack_scalars");
    let mut packed = 0_usize;
    for block_index in 0..function.blocks.len() {
        if !crate::opt_scope::block_pack(block_index) {
            continue;
        }
        let instrs = std::mem::take(&mut function.blocks[block_index].instrs);
        let (replacements, removed) = plan_block(&instrs);
        if replacements.is_empty() {
            function.blocks[block_index].instrs = instrs;
            continue;
        }
        packed += replacements.len();
        function.blocks[block_index].instrs = rebuild(function, instrs, &replacements, &removed);
    }
    if packed > 0 {
        record_applied("pack_scalars", packed as u64);
    } else {
        record_skip("pack_scalars", "no_run");
    }
    packed
}
