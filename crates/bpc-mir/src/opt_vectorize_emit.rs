use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirConst, MirFunction, MirInstr, MirSlot, MirTerminator, MirVRegInfo};
use crate::opt_vectorize_state::BodyState;
use bpc_typecheck::{IntKind, Ty, VectorElement};

pub fn fresh_vreg(function: &mut MirFunction, ty: Ty) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty,
        unique: false,
        disjoint: false,
    });
    id
}

pub fn fresh_i64(function: &mut MirFunction) -> MirVReg {
    fresh_vreg(function, Ty::Int(IntKind::I64))
}

pub fn fresh_bool(function: &mut MirFunction) -> MirVReg {
    fresh_vreg(function, Ty::Bool)
}

pub fn fresh_addr(function: &mut MirFunction) -> MirVReg {
    fresh_vreg(function, Ty::Int(IntKind::U64))
}

pub fn fresh_vec_slot(function: &mut MirFunction) -> MirSlotId {
    let id = MirSlotId::new(function.slots.len());
    function.slots.push(MirSlot {
        bytes: 32,
        align: 64,
        unique: false,
        disjoint: false,
    });
    id
}

pub fn lanes_for(kind: IntKind) -> u8 {
    match kind.size() {
        1 => 32,
        2 => 16,
        4 => 8,
        _ => 4,
    }
}

pub fn vector_ty(kind: IntKind) -> Ty {
    Ty::Vector {
        element: VectorElement::Int(kind),
        lanes: lanes_for(kind),
    }
}

pub fn pattern_for(value: u64, kind: IntKind) -> u64 {
    match kind.size() {
        1 => (value & 0xFF).wrapping_mul(0x0101_0101_0101_0101),
        2 => (value & 0xFFFF).wrapping_mul(0x0001_0001_0001_0001),
        4 => {
            let half = value & 0xFFFF_FFFF;
            half | (half << 32)
        }
        _ => value,
    }
}

pub fn normalize(value: u64, kind: IntKind) -> u64 {
    match kind.bits() {
        8 => value & 0xFF,
        16 => value & 0xFFFF,
        32 => value & 0xFFFF_FFFF,
        _ => value,
    }
}

pub fn non_be_int(ty: &Ty) -> Option<IntKind> {
    match ty {
        Ty::Int(kind) if !kind.is_big_endian() => Some(*kind),
        _ => None,
    }
}

pub fn record_kind(state: &mut BodyState, kind: IntKind) -> Result<(), &'static str> {
    match state.kind {
        Some(existing) if existing != kind => Err("mixed_types"),
        Some(_) => Ok(()),
        None => {
            state.kind = Some(kind);
            Ok(())
        }
    }
}

pub fn read_operands(instr: &MirInstr) -> Vec<MirVReg> {
    let mut out = Vec::new();
    match instr {
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
        MirInstr::Copy { source, .. }
        | MirInstr::Unary {
            operand: source, ..
        } => {
            out.push(*source);
        }
        MirInstr::Cast {
            operand: source, ..
        }
        | MirInstr::VectorUnary {
            operand: source, ..
        } => out.push(*source),
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorBinary { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. }
        | MirInstr::VectorSimd { left, right, .. } => {
            out.push(*left);
            out.push(*right);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            out.push(*source);
            out.push(*byte);
        }
        MirInstr::ShuffleLut { data, table, .. } => {
            out.push(*data);
            out.push(*table);
        }
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            out.push(*callee);
            out.extend(args.iter().copied());
            if let Some(sret) = sret {
                out.push(*sret);
            }
        }
        MirInstr::Offset { base, .. } => out.push(*base),
        MirInstr::Index { base, index, .. } => {
            out.push(*base);
            out.push(*index);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => out.push(*address),
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            out.push(*address);
            out.push(*value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            out.push(*dest);
            out.push(*source);
        }
        MirInstr::BoundsCheck { index, length } => {
            out.push(*index);
            out.push(*length);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            out.push(*condition);
            out.push(*then_value);
            out.push(*else_value);
        }
    }
    out
}

pub fn terminator_operands(terminator: Option<&MirTerminator>) -> Vec<MirVReg> {
    match terminator {
        Some(MirTerminator::Branch { condition, .. }) => vec![*condition],
        Some(MirTerminator::Return(Some(value))) => vec![*value],
        _ => Vec::new(),
    }
}

fn slot_address(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    slot: MirSlotId,
    offset: i64,
) -> MirVReg {
    let base = fresh_addr(function);
    out.push(MirInstr::SlotAddr { dest: base, slot });
    if offset == 0 {
        return base;
    }
    let dest = fresh_addr(function);
    out.push(MirInstr::Offset {
        dest,
        base,
        bytes: offset,
    });
    dest
}

pub fn emit_word_stores(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    slot: MirSlotId,
    pattern: u64,
) {
    let value = fresh_vreg(function, Ty::Int(IntKind::U64));
    out.push(MirInstr::Const {
        dest: value,
        value: MirConst::Int(pattern),
    });
    for offset in [0_i64, 8, 16, 24] {
        let address = slot_address(function, out, slot, offset);
        out.push(MirInstr::Store {
            address,
            value,
            ty: Ty::Int(IntKind::U64),
        });
    }
}

pub fn emit_lane_stores(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    slot: MirSlotId,
    kind: IntKind,
    value: MirVReg,
) {
    let size = i64::try_from(kind.size()).unwrap_or(8);
    for lane in 0..lanes_for(kind) {
        let offset = i64::from(lane).checked_mul(size).unwrap_or(0);
        let address = slot_address(function, out, slot, offset);
        out.push(MirInstr::Store {
            address,
            value,
            ty: Ty::Int(kind),
        });
    }
}

pub fn push_slot_addr(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    slot: MirSlotId,
) -> MirVReg {
    let dest = fresh_addr(function);
    out.push(MirInstr::SlotAddr { dest, slot });
    dest
}

pub fn push_const_i64(function: &mut MirFunction, out: &mut Vec<MirInstr>, value: i64) -> MirVReg {
    let dest = fresh_i64(function);
    out.push(MirInstr::Const {
        dest,
        value: MirConst::Int(value.cast_unsigned()),
    });
    dest
}

pub fn push_binary(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    op: bpc_parser::ast::BinaryOp,
    left: MirVReg,
    right: MirVReg,
) -> MirVReg {
    let dest = fresh_i64(function);
    out.push(MirInstr::Binary {
        dest,
        op,
        left,
        right,
    });
    dest
}
