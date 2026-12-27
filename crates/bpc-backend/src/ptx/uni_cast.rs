use crate::error::BackendError;
use crate::ptx::uni_prep::emit_narrow_normalize;
use bpc_typecheck::{IntKind, Ty};
use std::fmt::Write;

pub fn is_float(ty: &Ty) -> bool {
    matches!(ty, Ty::F32 | Ty::F64)
}

fn is_pointer_like(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::String | Ty::Null
    )
}

fn is_i32_bits(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Int(
            IntKind::I32 | IntKind::U32 | IntKind::I8 | IntKind::U8 | IntKind::I16 | IntKind::U16
        ) | Ty::Bool
    )
}

fn is_i64_bits(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(IntKind::I64 | IntKind::U64 | IntKind::BeU64)) || is_pointer_like(ty)
}

fn int_signed(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Int(IntKind::I8 | IntKind::I16 | IntKind::I32 | IntKind::I64)
    )
}

fn int_width(ty: &Ty) -> u32 {
    match ty {
        Ty::Int(kind) => kind.bits(),
        _ => 32,
    }
}

pub fn mov_suffix(ty: &Ty) -> &'static str {
    match ty {
        Ty::F32 => "f32",
        Ty::F64 => "f64",
        _ if is_i64_bits(ty) => "b64",
        _ => "b32",
    }
}

pub fn convert_value(
    out: &mut String,
    dst_ty: &Ty,
    dst: &str,
    src_ty: &Ty,
    src: &str,
) -> Result<(), BackendError> {
    if dst_ty == src_ty {
        if dst != src {
            let _ = writeln!(out, "    mov.{} {dst}, {src};", mov_suffix(dst_ty));
        }
        return Ok(());
    }
    if dst_ty.is_vector() || src_ty.is_vector() {
        return Err(BackendError::new(
            "vector value casts are not supported in PTX",
        ));
    }
    if *dst_ty == Ty::Void || *src_ty == Ty::Void {
        return Ok(());
    }
    if is_float(dst_ty) && is_float(src_ty) {
        let op = match src_ty {
            Ty::F32 => "cvt.f64.f32",
            _ => "cvt.rn.f32.f64",
        };
        let _ = writeln!(out, "    {op} {dst}, {src};");
        return Ok(());
    }
    if is_float(dst_ty) && is_int_like(src_ty) {
        let suffix = match src_ty {
            Ty::Bool => "u32",
            Ty::Int(kind) if kind.bits() <= 32 => {
                if int_signed(src_ty) {
                    "s32"
                } else {
                    "u32"
                }
            }
            _ => {
                if int_signed(src_ty) {
                    "s64"
                } else {
                    "u64"
                }
            }
        };
        let f = if matches!(dst_ty, Ty::F32) {
            "f32"
        } else {
            "f64"
        };
        let _ = writeln!(out, "    cvt.rn.{f}.{suffix} {dst}, {src};");
        return Ok(());
    }
    if is_int_like(dst_ty) && is_float(src_ty) {
        let f = if matches!(src_ty, Ty::F32) {
            "f32"
        } else {
            "f64"
        };
        if matches!(dst_ty, Ty::Bool) {
            let _ = writeln!(out, "    cvt.rzi.s32.{f} {dst}, {src};");
            let _ = writeln!(out, "    setp.ne.b32 %p0, {dst}, 0;");
            let _ = writeln!(out, "    selp.b32 {dst}, 1, 0, %p0;");
            return Ok(());
        }
        let suffix = if int_width(dst_ty) >= 64 {
            if int_signed(dst_ty) { "s64" } else { "u64" }
        } else if int_signed(dst_ty) {
            "s32"
        } else {
            "u32"
        };
        let _ = writeln!(out, "    cvt.rzi.{suffix}.{f} {dst}, {src};");
        emit_narrow_normalize(out, dst_ty, dst);
        return Ok(());
    }
    if is_pointer_like(dst_ty) || is_pointer_like(src_ty) {
        return convert_pointer_int(out, dst_ty, dst, src_ty, src);
    }
    if is_int_like(dst_ty) && is_int_like(src_ty) {
        convert_int_int(out, dst_ty, dst, src_ty, src);
        return Ok(());
    }
    Err(BackendError::new(format!(
        "unsupported PTX cast from `{src_ty:?}` to `{dst_ty:?}`"
    )))
}

fn is_int_like(ty: &Ty) -> bool {
    matches!(ty, Ty::Bool | Ty::Int(_)) || is_pointer_like(ty)
}

fn convert_pointer_int(
    out: &mut String,
    dst_ty: &Ty,
    dst: &str,
    src_ty: &Ty,
    src: &str,
) -> Result<(), BackendError> {
    if is_pointer_like(dst_ty) {
        if is_pointer_like(src_ty) || is_i64_bits(src_ty) {
            if dst != src {
                let _ = writeln!(out, "    mov.b64 {dst}, {src};");
            }
            return Ok(());
        }
        if is_i32_bits(src_ty) {
            let op = if int_signed(src_ty) { "s64" } else { "u64" };
            let _ = writeln!(out, "    cvt.{op}.s32 {dst}, {src};");
            return Ok(());
        }
    } else if is_pointer_like(src_ty) {
        if is_i64_bits(dst_ty) {
            if dst != src {
                let _ = writeln!(out, "    mov.b64 {dst}, {src};");
            }
            return Ok(());
        }
        if is_i32_bits(dst_ty) {
            let _ = writeln!(out, "    cvt.u32.u64 {dst}, {src};");
            emit_narrow_normalize(out, dst_ty, dst);
            return Ok(());
        }
    }
    Err(BackendError::new("unsupported PTX pointer conversion"))
}

fn convert_int_int(out: &mut String, dst_ty: &Ty, dst: &str, src_ty: &Ty, src: &str) {
    if matches!(dst_ty, Ty::Bool) {
        let src64 = matches!(
            src_ty,
            Ty::Int(IntKind::I64 | IntKind::U64 | IntKind::BeU64)
        );
        let op = if src64 { "b64" } else { "b32" };
        let _ = writeln!(out, "    setp.ne.{op} %p0, {src}, 0;");
        let _ = writeln!(out, "    selp.b32 {dst}, 1, 0, %p0;");
        return;
    }
    if matches!(src_ty, Ty::Bool) {
        if is_i64_bits(dst_ty) {
            let _ = writeln!(out, "    cvt.u64.u32 {dst}, {src};");
        } else if dst != src {
            let _ = writeln!(out, "    mov.b32 {dst}, {src};");
        }
        emit_narrow_normalize(out, dst_ty, dst);
        return;
    }
    let dst_wide = is_i64_bits(dst_ty);
    let src_wide = is_i64_bits(src_ty);
    match (src_wide, dst_wide) {
        (false, false) => {
            if dst != src {
                let _ = writeln!(out, "    mov.b32 {dst}, {src};");
            }
            emit_narrow_normalize(out, dst_ty, dst);
        }
        (false, true) => {
            let op = if int_signed(src_ty) { "s64" } else { "u64" };
            let _ = writeln!(out, "    cvt.{op}.s32 {dst}, {src};");
        }
        (true, false) => {
            let _ = writeln!(out, "    cvt.u32.u64 {dst}, {src};");
            emit_narrow_normalize(out, dst_ty, dst);
        }
        (true, true) => {
            if dst != src {
                let _ = writeln!(out, "    mov.b64 {dst}, {src};");
            }
        }
    }
}
