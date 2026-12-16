use crate::ir::MirConst;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{IntKind, Ty};

pub fn const_u64(value: &MirConst) -> Option<u64> {
    match value {
        MirConst::Int(bits) => Some(*bits),
        _ => None,
    }
}

pub fn is_float(ty: &Ty) -> bool {
    matches!(ty, Ty::F32 | Ty::F64)
}

pub fn fold_binary(op: BinaryOp, left: u64, right: u64, ty: &Ty) -> Option<u64> {
    if is_float(ty) {
        return None;
    }
    let a = left.cast_signed();
    let b = right.cast_signed();
    let value = match op {
        BinaryOp::Add => left.wrapping_add(right),
        BinaryOp::Subtract => left.wrapping_sub(right),
        BinaryOp::Multiply => left.wrapping_mul(right),
        BinaryOp::Divide => a.checked_div(b)?.cast_unsigned(),
        BinaryOp::Remainder => a.checked_rem(b)?.cast_unsigned(),
        BinaryOp::BitAnd => left & right,
        BinaryOp::BitOr => left | right,
        BinaryOp::BitXor => left ^ right,
        BinaryOp::ShiftLeft => left.wrapping_shl(shift_amount(right)),
        BinaryOp::ShiftRight => a.wrapping_shr(shift_amount(right)).cast_unsigned(),
        BinaryOp::Equal => u64::from(left == right),
        BinaryOp::NotEqual => u64::from(left != right),
        BinaryOp::Less => u64::from(a < b),
        BinaryOp::LessEqual => u64::from(a <= b),
        BinaryOp::Greater => u64::from(a > b),
        BinaryOp::GreaterEqual => u64::from(a >= b),
        BinaryOp::LogicalAnd => u64::from(a != 0 && b != 0),
        BinaryOp::LogicalOr => u64::from(a != 0 || b != 0),
    };
    Some(value)
}

fn shift_amount(value: u64) -> u32 {
    u32::try_from(value & 63).unwrap_or(0)
}

pub fn fold_unary(op: UnaryOp, value: u64, ty: &Ty) -> Option<u64> {
    if is_float(ty) {
        return None;
    }
    match op {
        UnaryOp::Negate => Some(value.wrapping_neg()),
        UnaryOp::Not => Some(u64::from(value == 0)),
        UnaryOp::BitNot => Some(!value),
        UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => Some(value),
    }
}

pub fn fold_cast(value: u64, source: &Ty, target: &Ty) -> Option<u64> {
    if is_float(source) || is_float(target) {
        return None;
    }
    match target {
        Ty::Bool => Some(u64::from(value != 0)),
        Ty::Int(kind) => Some(truncate(value, *kind)),
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) => Some(value),
        _ => None,
    }
}

pub fn truncate(value: u64, kind: IntKind) -> u64 {
    let bits = kind.bits();
    if bits >= 64 {
        return value;
    }
    if kind.is_signed() {
        let shift = 64_u32.saturating_sub(bits);
        value
            .wrapping_shl(shift)
            .cast_signed()
            .wrapping_shr(shift)
            .cast_unsigned()
    } else {
        let mask = 1_u64
            .checked_shl(bits)
            .map_or(u64::MAX, |shifted| shifted.wrapping_sub(1));
        value & mask
    }
}
