use crate::error::BackendError;
use crate::ptx::types::is_64;
use crate::ptx::uni::Uni;
use crate::ptx::uni_mem::{scalar_load_op, scalar_store_op};
use crate::ptx::uni_prep::{Space, emit_narrow_normalize};
use bpc_mir::{MirVReg, VectorSimdKind};
use bpc_typecheck::{Ty, VectorElement};
use std::fmt::Write;

pub(super) fn element_ty(element: VectorElement) -> Ty {
    match element {
        VectorElement::F32 => Ty::F32,
        VectorElement::F64 => Ty::F64,
        VectorElement::Int(kind) => Ty::Int(kind),
    }
}

pub(super) fn scratch(uni: &mut Uni<'_>, ty: &Ty) -> String {
    match ty {
        Ty::F32 => uni.new_f(),
        Ty::F64 => uni.new_fd(),
        _ if is_64(ty) => uni.new_rd(),
        _ => uni.new_r(),
    }
}

pub(super) fn offset_at(reg: &str, offset: u64) -> String {
    if offset == 0 {
        format!("[{reg}]")
    } else {
        format!("[{reg}+{offset}]")
    }
}

pub(super) fn raw_store_op(element_bytes: u64) -> &'static str {
    match element_bytes {
        1 => "u8",
        2 => "u16",
        4 => "u32",
        _ => "u64",
    }
}

impl Uni<'_> {
    pub fn emit_vector_simd(
        &mut self,
        dest: MirVReg,
        kind: VectorSimdKind,
        left: MirVReg,
        right: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(BackendError::new("VectorSimd on non-vector type"));
        };
        if lanes == 0 {
            return Err(BackendError::new("VectorSimd on empty vector"));
        }
        match kind {
            VectorSimdKind::Movemask => {
                self.emit_simd_movemask(dest, left, element, lanes);
                return Ok(());
            }
            VectorSimdKind::ReduceMax => {
                return self.emit_simd_reduce_max(dest, left, element, lanes);
            }
            VectorSimdKind::Cmpeq => {
                return self.emit_simd_cmpeq(dest, left, right, element, lanes);
            }
            _ => {}
        }
        let elem_ty = element_ty(element);
        let elem_bytes = element.size();
        let dest_reg = self.reg_of(dest);
        let left_reg = self.reg_of(left);
        let right_reg = self.reg_of(right);
        let dest_space = self.space_of(dest);
        let left_space = self.space_of(left);
        let right_space = self.space_of(right);
        let load_op = scalar_load_op(&elem_ty)?;
        let store_op = scalar_store_op(&elem_ty)?;
        for lane in 0..u64::from(lanes) {
            let offset = lane * elem_bytes;
            let lhs = scratch(self, &elem_ty);
            let rhs = scratch(self, &elem_ty);
            let result = scratch(self, &elem_ty);
            self.load_simd_lane(left_space, &left_reg, offset, load_op, &lhs);
            self.load_simd_lane(right_space, &right_reg, offset, load_op, &rhs);
            match kind {
                VectorSimdKind::Max => self.emit_simd_max_lane(element, &lhs, &rhs, &result),
                VectorSimdKind::SaturatingAdd | VectorSimdKind::SaturatingSubtract => {
                    self.emit_simd_saturate_lane(kind, element, &lhs, &rhs, &result)?;
                }
                VectorSimdKind::GaloisAdd | VectorSimdKind::GaloisSubtract => {
                    self.emit_simd_galois_lane(kind, element, &lhs, &rhs, &result)?;
                }
                VectorSimdKind::Cmpeq | VectorSimdKind::Movemask | VectorSimdKind::ReduceMax => {
                    return Err(BackendError::new("unexpected simd result kind"));
                }
            }
            if !matches!(elem_ty, Ty::F32 | Ty::F64) {
                emit_narrow_normalize(&mut self.out, &elem_ty, &result);
            }
            let _ = writeln!(
                self.out,
                "    st.{}.{store_op} {}, {result};",
                dest_space.name(),
                offset_at(&dest_reg, offset)
            );
        }
        Ok(())
    }

    pub(super) fn load_simd_lane(
        &mut self,
        space: Space,
        address: &str,
        offset: u64,
        load_op: &str,
        target: &str,
    ) {
        let _ = writeln!(
            self.out,
            "    ld.{}.{load_op} {target}, {};",
            space.name(),
            offset_at(address, offset)
        );
    }

    fn emit_simd_galois_lane(
        &mut self,
        kind: VectorSimdKind,
        element: VectorElement,
        lhs: &str,
        rhs: &str,
        result: &str,
    ) -> Result<(), BackendError> {
        let VectorElement::Int(int_kind) = element else {
            return Err(BackendError::new(
                "PTX Galois vector add requires 32-bit lanes",
            ));
        };
        if int_kind.bits() != 32 {
            return Err(BackendError::new(
                "PTX Galois vector add requires 32-bit lanes",
            ));
        }
        let op = if kind == VectorSimdKind::GaloisAdd {
            "add.u32"
        } else {
            "sub.u32"
        };
        let raw = self.new_r();
        let low = self.new_r();
        let high = self.new_r();
        let _ = writeln!(self.out, "    {op} {raw}, {lhs}, {rhs};");
        let _ = writeln!(self.out, "    and.b32 {low}, {raw}, 0x7FFFFFFF;");
        let _ = writeln!(self.out, "    shr.u32 {high}, {raw}, 31;");
        let _ = writeln!(self.out, "    add.u32 {result}, {low}, {high};");
        Ok(())
    }

    fn emit_simd_cmpeq(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        right: MirVReg,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        let elem_ty = element_ty(element);
        let elem_bytes = element.size();
        let dest_reg = self.reg_of(dest);
        let left_reg = self.reg_of(left);
        let right_reg = self.reg_of(right);
        let dest_space = self.space_of(dest);
        let left_space = self.space_of(left);
        let right_space = self.space_of(right);
        let load_op = scalar_load_op(&elem_ty)?;
        let store_op = raw_store_op(elem_bytes);
        let suffix = match element {
            VectorElement::F32 => "f32",
            VectorElement::F64 => "f64",
            VectorElement::Int(kind) => {
                if kind.bits() == 64 {
                    "u64"
                } else {
                    "u32"
                }
            }
        };
        for lane in 0..u64::from(lanes) {
            let offset = lane * elem_bytes;
            let lhs = scratch(self, &elem_ty);
            let rhs = scratch(self, &elem_ty);
            self.load_simd_lane(left_space, &left_reg, offset, load_op, &lhs);
            self.load_simd_lane(right_space, &right_reg, offset, load_op, &rhs);
            let pred = self.new_p();
            let _ = writeln!(self.out, "    setp.eq.{suffix} {pred}, {lhs}, {rhs};");
            if elem_bytes == 8 {
                let bits = self.new_rd();
                let _ = writeln!(self.out, "    selp.b64 {bits}, 1, 0, {pred};");
                let _ = writeln!(self.out, "    neg.s64 {bits}, {bits};");
                let _ = writeln!(
                    self.out,
                    "    st.{}.{store_op} {}, {bits};",
                    dest_space.name(),
                    offset_at(&dest_reg, offset)
                );
            } else {
                let bits = self.new_r();
                let _ = writeln!(self.out, "    selp.u32 {bits}, 1, 0, {pred};");
                let _ = writeln!(self.out, "    neg.s32 {bits}, {bits};");
                let _ = writeln!(
                    self.out,
                    "    st.{}.{store_op} {}, {bits};",
                    dest_space.name(),
                    offset_at(&dest_reg, offset)
                );
            }
        }
        Ok(())
    }
}
