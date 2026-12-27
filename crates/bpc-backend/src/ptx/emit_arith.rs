use crate::error::BackendError;
use crate::ptx::types::{is_64, signed};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;
use std::fmt::Write;

pub(crate) fn emit_int_const(
    out: &mut String,
    ty: &Ty,
    target: &str,
    bits: u64,
) -> Result<(), BackendError> {
    let _ = match ty {
        Ty::F32 => writeln!(out, "    mov.f32 {target}, 0f{:08X};", bits as u32),
        Ty::F64 => writeln!(out, "    mov.f64 {target}, 0d{bits:016X};"),
        Ty::Bool => writeln!(out, "    mov.u32 {target}, {};", u32::from(bits != 0)),
        _ if is_64(ty) => writeln!(out, "    mov.b64 {target}, {bits};"),
        _ => writeln!(out, "    mov.b32 {target}, {};", bits as u32),
    };
    Ok(())
}

pub(crate) fn emit_float_const(
    out: &mut String,
    kernel: &str,
    ty: &Ty,
    target: &str,
    text: &str,
) -> Result<(), BackendError> {
    let clean = text.trim().replace('_', "");
    match ty {
        Ty::F64 => {
            let value: f64 = clean.parse().map_err(|_| {
                BackendError::new(format!("kernel `{kernel}`: invalid f64 constant `{text}`"))
            })?;
            let _ = writeln!(out, "    mov.f64 {target}, 0d{:016X};", value.to_bits());
        }
        Ty::F32 => {
            let value: f32 = clean.parse().map_err(|_| {
                BackendError::new(format!("kernel `{kernel}`: invalid f32 constant `{text}`"))
            })?;
            let _ = writeln!(out, "    mov.f32 {target}, 0f{:08X};", value.to_bits());
        }
        _ => {
            let value: f32 = clean.parse().map_err(|_| {
                BackendError::new(format!(
                    "kernel `{kernel}`: invalid float constant `{text}`"
                ))
            })?;
            let _ = writeln!(out, "    mov.b32 {target}, 0x{:08X};", value.to_bits());
        }
    }
    Ok(())
}

pub(crate) fn arithmetic_line(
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

pub(crate) fn compare_op(op: BinaryOp) -> Option<&'static str> {
    match op {
        BinaryOp::Equal => Some("eq"),
        BinaryOp::NotEqual => Some("ne"),
        BinaryOp::Less => Some("lt"),
        BinaryOp::LessEqual => Some("le"),
        BinaryOp::Greater => Some("gt"),
        BinaryOp::GreaterEqual => Some("ge"),
        _ => None,
    }
}

pub(crate) fn float_suffix(ty: &Ty) -> &'static str {
    if matches!(ty, Ty::F64) { "f64" } else { "f32" }
}

pub(crate) fn is_signed_ty(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(kind) if signed(*kind))
}

pub(crate) fn int_suffix(ty: &Ty) -> &'static str {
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

pub(crate) fn bit_suffix(ty: &Ty) -> &'static str {
    if is_64(ty) { "b64" } else { "b32" }
}

pub(crate) fn scalar_ptx_type(ty: &Ty) -> &'static str {
    match ty {
        Ty::F32 => "f32",
        Ty::F64 => "f64",
        _ => int_suffix(ty),
    }
}

pub(crate) fn emit_scale(out: &mut String, wide: &str, scaled: &str, scale: u32) {
    if scale <= 1 {
        let _ = writeln!(out, "    mov.b64 {scaled}, {wide};");
    } else if scale.is_power_of_two() {
        let shift = scale.trailing_zeros();
        let _ = writeln!(out, "    shl.b64 {scaled}, {wide}, {shift};");
    } else {
        let _ = writeln!(out, "    mul.lo.u64 {scaled}, {wide}, {scale};");
    }
}
