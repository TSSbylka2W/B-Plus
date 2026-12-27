use crate::error::BackendError;
use crate::ptx::types::{is_64, signed};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

pub fn arithmetic_line(
    op: BinaryOp,
    ty: &Ty,
    target: &str,
    lhs: &str,
    rhs: &str,
    kernel: &str,
) -> Result<String, BackendError> {
    if op == BinaryOp::LogicalAnd {
        return Ok(format!("and.b32 {target}, {lhs}, {rhs};"));
    }
    if op == BinaryOp::LogicalOr {
        return Ok(format!("or.b32 {target}, {lhs}, {rhs};"));
    }
    let bits = bit_suffix(ty);
    let is_float = matches!(ty, Ty::F32 | Ty::F64);
    let suffix = if is_float {
        float_suffix(ty)
    } else {
        int_suffix(ty)
    };
    let line = match op {
        BinaryOp::Add => format!("add.{suffix} {target}, {lhs}, {rhs};"),
        BinaryOp::Subtract => format!("sub.{suffix} {target}, {lhs}, {rhs};"),
        BinaryOp::Multiply if is_float => format!("mul.{suffix} {target}, {lhs}, {rhs};"),
        BinaryOp::Multiply => format!("mul.lo.{suffix} {target}, {lhs}, {rhs};"),
        BinaryOp::Divide if is_float => format!("div.rn.{suffix} {target}, {lhs}, {rhs};"),
        BinaryOp::Divide => format!("div.{suffix} {target}, {lhs}, {rhs};"),
        BinaryOp::Remainder if is_float => {
            return Err(BackendError::new(format!(
                "kernel `{kernel}`: floating-point remainder is not supported by PTX"
            )));
        }
        BinaryOp::Remainder => format!("rem.{suffix} {target}, {lhs}, {rhs};"),
        BinaryOp::BitAnd if !is_64(ty) => {
            format!("lop3.b32 {target}, {lhs}, {rhs}, {lhs}, 0xC0;")
        }
        BinaryOp::BitOr if !is_64(ty) => {
            format!("lop3.b32 {target}, {lhs}, {rhs}, {lhs}, 0xFC;")
        }
        BinaryOp::BitXor if !is_64(ty) => {
            format!("lop3.b32 {target}, {lhs}, {rhs}, {lhs}, 0x3C;")
        }
        BinaryOp::BitAnd => format!("and.{bits} {target}, {lhs}, {rhs};"),
        BinaryOp::BitOr => format!("or.{bits} {target}, {lhs}, {rhs};"),
        BinaryOp::BitXor => format!("xor.{bits} {target}, {lhs}, {rhs};"),
        BinaryOp::ShiftLeft => format!("shl.{bits} {target}, {lhs}, {rhs};"),
        BinaryOp::ShiftRight => {
            let mode = if is_signed_ty(ty) { "s" } else { "u" };
            let width = if is_64(ty) { "64" } else { "32" };
            format!("shr.{mode}{width} {target}, {lhs}, {rhs};")
        }
        other => {
            return Err(BackendError::new(format!(
                "kernel `{kernel}`: binary operator {other:?} is not supported by PTX"
            )));
        }
    };
    Ok(line)
}

pub fn float_suffix(ty: &Ty) -> &'static str {
    if matches!(ty, Ty::F64) { "f64" } else { "f32" }
}

pub fn is_signed_ty(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(kind) if signed(*kind))
}

pub fn int_suffix(ty: &Ty) -> &'static str {
    match ty {
        Ty::Int(kind) if kind.bits() <= 32 => {
            if signed(*kind) {
                "s32"
            } else {
                "u32"
            }
        }
        Ty::Int(kind) => {
            if signed(*kind) {
                "s64"
            } else {
                "u64"
            }
        }
        _ if is_64(ty) => "u64",
        _ => "u32",
    }
}

pub fn bit_suffix(ty: &Ty) -> &'static str {
    if is_64(ty) { "b64" } else { "b32" }
}
