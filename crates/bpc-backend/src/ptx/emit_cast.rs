use crate::error::BackendError;
use crate::ptx::emit::FnEmit;
use crate::ptx::emit_arith::scalar_ptx_type;
use crate::ptx::types::{is_64, reg, vreg_ty};
use bpc_mir::MirVReg;
use bpc_typecheck::Ty;
use std::fmt::Write;

impl FnEmit<'_> {
    pub(crate) fn emit_cast(
        &mut self,
        dest: MirVReg,
        operand: MirVReg,
        _target: &Ty,
    ) -> Result<(), BackendError> {
        let dest_ty = vreg_ty(self.function, dest);
        let src_ty = vreg_ty(self.function, operand);
        let dst = reg(&dest_ty, dest.index());
        let src = reg(&src_ty, operand.index());
        let both_float =
            matches!(dest_ty, Ty::F32 | Ty::F64) && matches!(src_ty, Ty::F32 | Ty::F64);
        let both_integer =
            !matches!(dest_ty, Ty::F32 | Ty::F64) && !matches!(src_ty, Ty::F32 | Ty::F64);
        let plain = !matches!(dest_ty, Ty::Bool) && !matches!(src_ty, Ty::Bool);
        if dest_ty == src_ty || (both_integer && plain && spacing(&dest_ty) == spacing(&src_ty)) {
            if dst != src {
                let _ = writeln!(
                    self.out,
                    "    mov.{} {dst}, {src};",
                    cast_move_suffix(&dest_ty)
                );
            }
            return Ok(());
        }
        if matches!(dest_ty, Ty::Bool) {
            let src_tok = scalar_ptx_type(&src_ty);
            let _ = writeln!(self.out, "    setp.ne.{src_tok} %p1, {src}, 0;");
            let _ = writeln!(self.out, "    selp.u32 {dst}, 1, 0, %p1;");
            return Ok(());
        }
        let dest_tok = cast_dest_token(&dest_ty, &src_ty);
        let src_tok = scalar_ptx_type(&src_ty);
        let prefix = if matches!(dest_ty, Ty::F32 | Ty::F64) {
            if both_float { "cvt" } else { "cvt.rn" }
        } else if matches!(src_ty, Ty::F32 | Ty::F64) {
            "cvt.rzi"
        } else {
            "cvt"
        };
        let _ = writeln!(self.out, "    {prefix}.{dest_tok}.{src_tok} {dst}, {src};");
        Ok(())
    }
}

fn spacing(ty: &Ty) -> u32 {
    match ty {
        Ty::Bool => 32,
        Ty::Int(kind) => kind.bits(),
        Ty::F32 => 32,
        Ty::F64 => 64,
        _ if is_64(ty) => 64,
        _ => 32,
    }
}

fn cast_move_suffix(ty: &Ty) -> &'static str {
    match ty {
        Ty::F32 => "f32",
        Ty::F64 => "f64",
        _ if is_64(ty) => "b64",
        _ => "b32",
    }
}

fn cast_dest_token(dest: &Ty, src: &Ty) -> &'static str {
    if is_64(dest) && !matches!(dest, Ty::Int(_) | Ty::F64) {
        if matches!(src, Ty::Int(kind) if crate::ptx::types::signed(*kind)) {
            "s64"
        } else {
            "u64"
        }
    } else {
        scalar_ptx_type(dest)
    }
}
