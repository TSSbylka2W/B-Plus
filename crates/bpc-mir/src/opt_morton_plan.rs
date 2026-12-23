use crate::ids::MirVReg;
use crate::ir::MirFunction;
use crate::opt_morton_bits::linear_to_morton;
use crate::opt_morton_scan::{DerivKind, Derived, SlotState};
use bpc_typecheck::Ty;
use std::collections::HashMap;

const MIN_SIDE: u64 = 4;
const MAX_SIDE: u64 = 4096;

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Layout {
    pub elem: u64,
    pub dims: usize,
    pub bits: u32,
}

#[derive(Clone, Copy)]
pub enum Edit {
    Offset(i64),
    Index {
        index: MirVReg,
        bits: u32,
        dims: usize,
    },
}

#[derive(Clone, Copy)]
pub struct Pending {
    pub block: usize,
    pub pos: usize,
    pub edit: Edit,
}

#[derive(Clone, Copy)]
pub struct QueryEntry {
    pub slot: usize,
    pub block: usize,
    pub pos: usize,
    pub index: MirVReg,
    pub dims: usize,
    pub bits: u32,
    pub limit: i64,
}

pub fn shape(elements: u64) -> Option<(usize, u64)> {
    if elements < 2 || !elements.is_power_of_two() {
        return None;
    }
    let zeros = elements.trailing_zeros();
    if zeros.is_multiple_of(2) {
        let side = 1_u64.checked_shl(zeros / 2)?;
        if is_usable_side(side) {
            return Some((2, side));
        }
    }
    if zeros.is_multiple_of(3) {
        let side = 1_u64.checked_shl(zeros / 3)?;
        if is_usable_side(side) {
            return Some((3, side));
        }
    }
    None
}

fn is_usable_side(side: u64) -> bool {
    (MIN_SIDE..=MAX_SIDE).contains(&side) && side.is_power_of_two()
}

fn index_is_64_bit(function: &MirFunction, index: MirVReg) -> bool {
    matches!(
        function.vregs.get(index.index()).map(|info| &info.ty),
        Some(Ty::Int(kind)) if kind.bits() == 64
    )
}

fn moved_bytes(linear: u64, bits: u32, dims: usize, elem: u64) -> Option<(u64, i64)> {
    let moved = linear_to_morton(linear, bits, dims).checked_mul(elem)?;
    let signed = i64::try_from(moved).ok()?;
    Some((moved, signed))
}

fn plan_offset(
    entry: &Derived,
    byte_offset: i64,
    elem: u64,
    elements: u64,
    dims: usize,
    bits: u32,
    pending: &mut Vec<Pending>,
) -> bool {
    if byte_offset < 0 {
        return false;
    }
    let unsigned = byte_offset.cast_unsigned();
    if !unsigned.is_multiple_of(elem) {
        return false;
    }
    let linear = unsigned / elem;
    if linear >= elements {
        return false;
    }
    let Some((moved, signed)) = moved_bytes(linear, bits, dims, elem) else {
        return false;
    };
    if moved != unsigned {
        pending.push(Pending {
            block: entry.block,
            pos: entry.pos,
            edit: Edit::Offset(signed),
        });
    }
    true
}

struct IndexRequest<'a> {
    function: &'a MirFunction,
    entry: &'a Derived,
    index: MirVReg,
    scale: u32,
    elem: u64,
    elements: u64,
    dims: usize,
    bits: u32,
    consts: &'a HashMap<MirVReg, i64>,
}

fn plan_index_access(
    request: &IndexRequest<'_>,
    queries: &mut Vec<QueryEntry>,
    pending: &mut Vec<Pending>,
) -> bool {
    if u64::from(request.scale) != request.elem {
        return false;
    }
    if let Some(linear) = request.consts.get(&request.index).copied() {
        let Some(unsigned) = u64::try_from(linear).ok() else {
            return false;
        };
        if unsigned >= request.elements {
            return false;
        }
        let Some((moved, signed)) = moved_bytes(unsigned, request.bits, request.dims, request.elem)
        else {
            return false;
        };
        if moved != unsigned.saturating_mul(request.elem) {
            pending.push(Pending {
                block: request.entry.block,
                pos: request.entry.pos,
                edit: Edit::Offset(signed),
            });
        }
        return true;
    }
    if !index_is_64_bit(request.function, request.index) {
        return false;
    }
    if !crate::opt_morton_linear::index_is_grid_linear(request.function, request.index) {
        return false;
    }
    let Ok(limit) = i64::try_from(request.elements) else {
        return false;
    };
    queries.push(QueryEntry {
        slot: request.entry.slot,
        block: request.entry.block,
        pos: request.entry.pos,
        index: request.index,
        dims: request.dims,
        bits: request.bits,
        limit,
    });
    true
}

pub fn plan_slot(
    function: &MirFunction,
    slot: usize,
    state: &SlotState,
    derived: &[Derived],
    consts: &HashMap<MirVReg, i64>,
    queries: &mut Vec<QueryEntry>,
    pending: &mut Vec<Pending>,
) -> Option<Layout> {
    let elem = state.elem.filter(|elem| *elem != 0)?;
    let bytes = u64::from(function.slots.get(slot).map_or(0, |entry| entry.bytes));
    if bytes == 0 || !bytes.is_multiple_of(elem) {
        return None;
    }
    let elements = bytes / elem;
    let (dims, side) = shape(elements)?;
    let bits = side.trailing_zeros();
    for entry in derived.iter().filter(|entry| entry.slot == slot) {
        if !entry.used {
            continue;
        }
        let ok = match entry.kind {
            DerivKind::Offset(byte_offset) => {
                plan_offset(entry, byte_offset, elem, elements, dims, bits, pending)
            }
            DerivKind::Index { index, scale } => {
                let request = IndexRequest {
                    function,
                    entry,
                    index,
                    scale,
                    elem,
                    elements,
                    dims,
                    bits,
                    consts,
                };
                plan_index_access(&request, queries, pending)
            }
        };
        if !ok {
            return None;
        }
    }
    Some(Layout { elem, dims, bits })
}
