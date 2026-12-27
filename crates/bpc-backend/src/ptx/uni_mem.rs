use crate::error::BackendError;
use crate::ptx::types::is_64;
use crate::ptx::uni::Uni;
use crate::ptx::uni_cast::is_float;
use crate::ptx::uni_prep::{Space, emit_narrow_normalize, global_symbol};
use bpc_mir::MirVReg;
use bpc_typecheck::{IntKind, Ty};
use std::fmt::Write;

impl Uni<'_> {
    pub(crate) fn emit_slot_addr(&mut self, dest: MirVReg, slot: usize) -> Result<(), BackendError> {
        let target = self.reg_of(dest);
        let _ = writeln!(self.out, "    mov.u64 {target}, __slot{slot};");
        Ok(())
    }

    pub(crate) fn emit_global_addr(
        &mut self,
        dest: MirVReg,
        global: usize,
    ) -> Result<(), BackendError> {
        let target = self.reg_of(dest);
        let symbol = global_symbol(&self.function.name, global);
        let _ = writeln!(self.out, "    mov.u64 {target}, {symbol};");
        Ok(())
    }

    pub(crate) fn emit_index(
        &mut self,
        dest: MirVReg,
        base: MirVReg,
        index: MirVReg,
        scale: u32,
    ) -> Result<(), BackendError> {
        let target = self.reg_of(dest);
        let base_reg = self.reg_of(base);
        let idx_reg = self.reg_of(index);
        let idx_ty = self.vty(index);
        let wide = if is_64(&idx_ty) {
            idx_reg
        } else {
            let tmp = self.new_rd();
            if matches!(idx_ty, Ty::Int(IntKind::I8 | IntKind::I16 | IntKind::I32)) {
                let _ = writeln!(self.out, "    cvt.s64.s32 {tmp}, {idx_reg};");
            } else {
                let _ = writeln!(self.out, "    cvt.u64.u32 {tmp}, {idx_reg};");
            }
            tmp
        };
        if scale <= 1 {
            let _ = writeln!(self.out, "    add.u64 {target}, {base_reg}, {wide};");
        } else if scale.is_power_of_two() {
            let shift = scale.trailing_zeros();
            let scaled = self.new_rd();
            let _ = writeln!(self.out, "    shl.b64 {scaled}, {wide}, {shift};");
            let _ = writeln!(self.out, "    add.u64 {target}, {base_reg}, {scaled};");
        } else {
            let scaled = self.new_rd();
            let _ = writeln!(self.out, "    mul.lo.u64 {scaled}, {wide}, {scale};");
            let _ = writeln!(self.out, "    add.u64 {target}, {base_reg}, {scaled};");
        }
        Ok(())
    }

    pub(crate) fn emit_offset(
        &mut self,
        dest: MirVReg,
        base: MirVReg,
        bytes: i64,
    ) -> Result<(), BackendError> {
        let target = self.reg_of(dest);
        let base_reg = self.reg_of(base);
        if bytes == 0 {
            if target != base_reg {
                let _ = writeln!(self.out, "    mov.b64 {target}, {base_reg};");
            }
        } else if bytes > 0 {
            let _ = writeln!(self.out, "    add.u64 {target}, {base_reg}, {bytes};");
        } else {
            let magnitude = bytes.unsigned_abs();
            let _ = writeln!(self.out, "    sub.u64 {target}, {base_reg}, {magnitude};");
        }
        Ok(())
    }

    pub(crate) fn emit_load(
        &mut self,
        dest: MirVReg,
        address: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        if matches!(ty, Ty::Void) {
            return Ok(());
        }
        let op = load_op(ty)?;
        let space = self.space_of(address).name();
        let target = self.reg_of(dest);
        let addr = self.reg_of(address);
        let _ = writeln!(self.out, "    ld.{space}.{op} {target}, [{addr}];");
        if !is_float(ty) && !matches!(ty, Ty::Bool | Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_)) {
            emit_narrow_normalize(&mut self.out, ty, &target);
        }
        Ok(())
    }

    pub(crate) fn emit_store(
        &mut self,
        address: MirVReg,
        value: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        if matches!(ty, Ty::Void) {
            return Ok(());
        }
        let op = store_op(ty)?;
        let space = self.space_of(address).name();
        let source = self.reg_of(value);
        let addr = self.reg_of(address);
        let _ = writeln!(self.out, "    st.{space}.{op} [{addr}], {source};");
        Ok(())
    }

    pub(crate) fn emit_prefetch(&mut self, address: MirVReg) -> Result<(), BackendError> {
        if self.space_of(address) != Space::Global {
            return Ok(());
        }
        let addr = self.reg_of(address);
        let _ = writeln!(self.out, "    prefetch.global.L2 [{addr}];");
        Ok(())
    }
}

fn load_op(ty: &Ty) -> Result<&'static str, BackendError> {
    match ty {
        Ty::F32 => Ok("f32"),
        Ty::F64 => Ok("f64"),
        Ty::Bool => Ok("u8"),
        Ty::Int(IntKind::I8) => Ok("s8"),
        Ty::Int(IntKind::U8) => Ok("u8"),
        Ty::Int(IntKind::I16) => Ok("s16"),
        Ty::Int(IntKind::U16 | IntKind::BeU16) => Ok("u16"),
        Ty::Int(IntKind::I32) => Ok("s32"),
        Ty::Int(IntKind::U32 | IntKind::BeU32) => Ok("u32"),
        Ty::Int(IntKind::I64 | IntKind::U64 | IntKind::BeU64) => Ok("u64"),
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::String | Ty::Null => Ok("u64"),
        other => Err(BackendError::new(format!(
            "unsupported PTX load type `{other:?}`"
        ))),
    }
}

fn store_op(ty: &Ty) -> Result<&'static str, BackendError> {
    match ty {
        Ty::F32 => Ok("f32"),
        Ty::F64 => Ok("f64"),
        Ty::Bool => Ok("u8"),
        Ty::Int(IntKind::I8 | IntKind::U8) => Ok("u8"),
        Ty::Int(IntKind::I16 | IntKind::U16 | IntKind::BeU16) => Ok("u16"),
        Ty::Int(IntKind::I32 | IntKind::U32 | IntKind::BeU32) => Ok("u32"),
        Ty::Int(IntKind::I64 | IntKind::U64 | IntKind::BeU64) => Ok("u64"),
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::String | Ty::Null => Ok("u64"),
        other => Err(BackendError::new(format!(
            "unsupported PTX store type `{other:?}`"
        ))),
    }
}

pub(crate) fn scalar_load_op(ty: &Ty) -> Result<&'static str, BackendError> {
    load_op(ty)
}

pub(crate) fn scalar_store_op(ty: &Ty) -> Result<&'static str, BackendError> {
    store_op(ty)
}
