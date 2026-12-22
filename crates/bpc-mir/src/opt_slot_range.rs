use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt::defined_vreg;
use crate::opt_range::Range;
use crate::opt_range_ops::{binary_range, unary_range};
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

const EVAL_DEPTH: usize = 24;
const PROPAGATION_PASSES: usize = 8;
const MASK32: Range = Range {
    lo: 0,
    hi: 0xffff_ffff,
};

pub struct SlotRanges {
    addr_slot: HashMap<MirVReg, MirSlotId>,
    values: HashMap<MirSlotId, Range>,
}

impl SlotRanges {
    pub fn build(function: &MirFunction) -> Self {
        let defs = single_defs(function);
        let addr_slot = address_slots(&defs);
        let mut values = stored_values(function, &defs, &addr_slot);
        propagate_copies(function, &addr_slot, &mut values);
        mark_escapes(function, &addr_slot, &mut values);
        Self { addr_slot, values }
    }

    pub fn load_range(&self, address: MirVReg) -> Option<Range> {
        let slot = self.addr_slot.get(&address)?;
        self.values.get(slot).copied()
    }
}

fn bump_def(counts: &mut [u32], reg: MirVReg) {
    if let Some(count) = counts.get_mut(reg.index()) {
        *count = count.saturating_add(1);
    }
}

fn single_defs(function: &MirFunction) -> HashMap<MirVReg, &MirInstr> {
    let mut counts = vec![0u32; function.vregs.len()];
    for param in &function.params {
        bump_def(&mut counts, *param);
    }
    if let Some(sret) = function.sret {
        bump_def(&mut counts, sret);
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = defined_vreg(instr) {
                bump_def(&mut counts, dest);
            }
        }
    }
    let mut defs = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = defined_vreg(instr)
                && counts.get(dest.index()).copied() == Some(1)
            {
                defs.insert(dest, instr);
            }
        }
    }
    defs
}

fn base_slot(map: &HashMap<MirVReg, MirSlotId>, instr: &MirInstr) -> Option<MirSlotId> {
    match instr {
        MirInstr::SlotAddr { slot, .. } => Some(*slot),
        MirInstr::Copy { source, .. }
        | MirInstr::Offset { base: source, .. }
        | MirInstr::Index { base: source, .. } => map.get(source).copied(),
        _ => None,
    }
}

fn address_slots(defs: &HashMap<MirVReg, &MirInstr>) -> HashMap<MirVReg, MirSlotId> {
    let mut map = HashMap::new();
    for _ in 0..PROPAGATION_PASSES {
        let mut changed = false;
        for (&dest, instr) in defs {
            if map.contains_key(&dest) {
                continue;
            }
            if let Some(slot) = base_slot(&map, instr) {
                map.insert(dest, slot);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    map
}

fn merge(values: &mut HashMap<MirSlotId, Range>, slot: MirSlotId, range: Range) {
    match values.get_mut(&slot) {
        Some(current) => *current = current.union(range),
        None => {
            values.insert(slot, range);
        }
    }
}

fn stored_values(
    function: &MirFunction,
    defs: &HashMap<MirVReg, &MirInstr>,
    addr_slot: &HashMap<MirVReg, MirSlotId>,
) -> HashMap<MirSlotId, Range> {
    let mut values = HashMap::new();
    let mut memo = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            match instr {
                MirInstr::Zero { address, .. } => {
                    if let Some(slot) = addr_slot.get(address) {
                        merge(&mut values, *slot, Range::constant(0));
                    }
                }
                MirInstr::Store { address, value, ty } => {
                    if let Some(slot) = addr_slot.get(address) {
                        let range = if matches!(ty, Ty::Bool) {
                            Range { lo: 0, hi: 1 }
                        } else {
                            value_range(defs, *value, EVAL_DEPTH, &mut memo)
                        };
                        merge(&mut values, *slot, range);
                    }
                }
                MirInstr::StoreBe { address, kind, .. } => {
                    if let Some(slot) = addr_slot.get(address) {
                        merge(&mut values, *slot, kind_range(*kind));
                    }
                }
                _ => {}
            }
        }
    }
    values
}

fn kind_range(kind: IntKind) -> Range {
    match kind {
        IntKind::I8 => Range { lo: -128, hi: 127 },
        IntKind::I16 => Range {
            lo: -32_768,
            hi: 32_767,
        },
        IntKind::I32 => Range {
            lo: i64::from(i32::MIN),
            hi: i64::from(i32::MAX),
        },
        IntKind::I64 => Range::top(),
        IntKind::U8 => Range { lo: 0, hi: 255 },
        IntKind::U16 | IntKind::BeU16 => Range { lo: 0, hi: 65_535 },
        IntKind::U32 | IntKind::BeU32 => MASK32,
        IntKind::U64 | IntKind::BeU64 => Range {
            lo: 0,
            hi: i64::MAX,
        },
    }
}

fn value_range(
    defs: &HashMap<MirVReg, &MirInstr>,
    reg: MirVReg,
    depth: usize,
    memo: &mut HashMap<MirVReg, Range>,
) -> Range {
    if depth == 0 {
        return Range::top();
    }
    if let Some(range) = memo.get(&reg) {
        return *range;
    }
    memo.insert(reg, Range::top());
    let range = match defs.get(&reg) {
        Some(MirInstr::Const {
            value: MirConst::Int(bits),
            ..
        }) => Range::constant(bits.cast_signed()),
        Some(MirInstr::Copy { source, .. }) => value_range(defs, *source, depth - 1, memo),
        Some(MirInstr::Binary {
            op, left, right, ..
        }) => binary_range(
            *op,
            value_range(defs, *left, depth - 1, memo),
            value_range(defs, *right, depth - 1, memo),
        ),
        Some(MirInstr::Unary { op, operand, .. }) => {
            unary_range(*op, value_range(defs, *operand, depth - 1, memo))
        }
        Some(MirInstr::Cast {
            target: Ty::Bool, ..
        }) => Range { lo: 0, hi: 1 },
        Some(MirInstr::Select {
            then_value,
            else_value,
            ..
        }) => value_range(defs, *then_value, depth - 1, memo).union(value_range(
            defs,
            *else_value,
            depth - 1,
            memo,
        )),
        _ => Range::top(),
    };
    memo.insert(reg, range);
    range
}

fn propagate_copies(
    function: &MirFunction,
    addr_slot: &HashMap<MirVReg, MirSlotId>,
    values: &mut HashMap<MirSlotId, Range>,
) {
    for _ in 0..PROPAGATION_PASSES {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                let MirInstr::MemCopy { dest, source, .. } = instr else {
                    continue;
                };
                let Some(dest_slot) = addr_slot.get(dest) else {
                    continue;
                };
                let incoming = addr_slot
                    .get(source)
                    .and_then(|source_slot| values.get(source_slot).copied())
                    .unwrap_or_else(Range::top);
                let merged = values
                    .get(dest_slot)
                    .copied()
                    .map_or(incoming, |current| current.union(incoming));
                if values.get(dest_slot) != Some(&merged) {
                    values.insert(*dest_slot, merged);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn mark_escapes(
    function: &MirFunction,
    addr_slot: &HashMap<MirVReg, MirSlotId>,
    values: &mut HashMap<MirSlotId, Range>,
) {
    for block in &function.blocks {
        for instr in &block.instrs {
            let MirInstr::Call { args, sret, .. } = instr else {
                continue;
            };
            for reg in args.iter().chain(sret.iter()) {
                if let Some(slot) = addr_slot.get(reg) {
                    values.insert(*slot, Range::top());
                }
            }
        }
    }
}
