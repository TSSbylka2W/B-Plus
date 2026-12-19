use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr};
use crate::opt_const::is_float;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

pub fn simplify_binary(
    op: BinaryOp,
    dest: MirVReg,
    left: MirVReg,
    right: MirVReg,
    left_value: Option<u64>,
    right_value: Option<u64>,
    ty: &Ty,
) -> MirInstr {
    if is_float(ty) {
        return keep(dest, op, left, right);
    }
    let l = left_value;
    let r = right_value;
    let copy = |source| MirInstr::Copy { dest, source };
    let constant = |value| MirInstr::Const {
        dest,
        value: MirConst::Int(value),
    };
    match op {
        BinaryOp::Add | BinaryOp::BitOr | BinaryOp::BitXor => match (l, r) {
            (_, Some(0)) => copy(left),
            (Some(0), _) => copy(right),
            _ => keep(dest, op, left, right),
        },
        BinaryOp::Subtract | BinaryOp::ShiftLeft | BinaryOp::ShiftRight => match r {
            Some(0) => copy(left),
            _ => keep(dest, op, left, right),
        },
        BinaryOp::Multiply => match (l, r) {
            (Some(0), _) | (_, Some(0)) => constant(0),
            (_, Some(1)) => copy(left),
            (Some(1), _) => copy(right),
            _ => keep(dest, op, left, right),
        },
        BinaryOp::Divide => match r {
            Some(1) => copy(left),
            _ => keep(dest, op, left, right),
        },
        BinaryOp::Remainder => match r {
            Some(1) => constant(0),
            _ => keep(dest, op, left, right),
        },
        BinaryOp::BitAnd | BinaryOp::LogicalAnd => match (l, r) {
            (Some(0), _) | (_, Some(0)) => constant(0),
            _ => keep(dest, op, left, right),
        },
        _ => keep(dest, op, left, right),
    }
}

fn keep(dest: MirVReg, op: BinaryOp, left: MirVReg, right: MirVReg) -> MirInstr {
    MirInstr::Binary {
        dest,
        op,
        left,
        right,
    }
}
