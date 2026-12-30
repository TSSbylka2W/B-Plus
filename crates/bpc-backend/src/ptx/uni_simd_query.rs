use crate::error::BackendError;
use crate::ptx::types::is_64;
use crate::ptx::uni::Uni;
use crate::ptx::uni_mem::scalar_load_op;
use crate::ptx::uni_prep::Space;
use crate::ptx::uni_simd_vec::{element_ty, offset_at, raw_store_op, scratch};
use bpc_mir::MirVReg;
use bpc_typecheck::{Ty, VectorElement};
use std::fmt::Write;

impl Uni<'_> {
    pub(super) fn emit_simd_movemask(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        element: VectorElement,
        lanes: u8,
    ) {
        if lanes == 32 {
            self.emit_simd_movemask_warp(dest, left, element);
            return;
        }
        let elem_bytes = element.size();
        let target = self.reg_of(dest);
        let address = self.reg_of(left);
        let space = self.space_of(left);
        let _ = writeln!(self.out, "    mov.b64 {target}, 0;");
        for lane in 0..u64::from(lanes).min(64) {
            let offset = lane * elem_bytes;
            let bit = self.load_simd_lane_bit(space, &address, offset, elem_bytes);
            if lane > 0 {
                let _ = writeln!(self.out, "    shl.b64 {bit}, {bit}, {lane};");
            }
            let _ = writeln!(self.out, "    or.b64 {target}, {target}, {bit};");
        }
    }

    fn load_simd_lane_bit(
        &mut self,
        space: Space,
        address: &str,
        offset: u64,
        width: u64,
    ) -> String {
        let bit = self.new_rd();
        if width == 8 {
            let raw = self.new_rd();
            let _ = writeln!(
                self.out,
                "    ld.{}.u64 {raw}, {};",
                space.name(),
                offset_at(address, offset)
            );
            let _ = writeln!(self.out, "    shr.u64 {bit}, {raw}, 63;");
            return bit;
        }
        let raw = self.new_r();
        let small = self.new_r();
        let store_op = raw_store_op(width);
        let shift = width * 8 - 1;
        let _ = writeln!(
            self.out,
            "    ld.{}.{store_op} {raw}, {};",
            space.name(),
            offset_at(address, offset)
        );
        let _ = writeln!(self.out, "    shr.u32 {small}, {raw}, {shift};");
        let _ = writeln!(self.out, "    cvt.u64.u32 {bit}, {small};");
        bit
    }

    pub(super) fn emit_simd_reduce_max(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        if lanes == 32 {
            return self.emit_simd_reduce_max_warp(dest, left, element);
        }
        let elem_ty = element_ty(element);
        let elem_bytes = element.size();
        let target = self.reg_of(dest);
        let address = self.reg_of(left);
        let space = self.space_of(left);
        let load_op = scalar_load_op(&elem_ty)?;
        let best = scratch(self, &elem_ty);
        self.load_simd_lane(space, &address, 0, load_op, &best);
        for lane in 1..u64::from(lanes) {
            let current = scratch(self, &elem_ty);
            let next = scratch(self, &elem_ty);
            self.load_simd_lane(space, &address, lane * elem_bytes, load_op, &current);
            self.emit_simd_max_lane(element, &best, &current, &next);
            self.move_simd_value(&elem_ty, &best, &next);
        }
        self.move_simd_value(&elem_ty, &target, &best);
        if !matches!(elem_ty, Ty::F32 | Ty::F64) {
            crate::ptx::uni_prep::emit_narrow_normalize(&mut self.out, &elem_ty, &target);
        }
        Ok(())
    }

    pub(super) fn move_simd_value(&mut self, ty: &Ty, dest: &str, source: &str) {
        let suffix = match ty {
            Ty::F32 => "f32",
            Ty::F64 => "f64",
            _ if is_64(ty) => "b64",
            _ => "b32",
        };
        let _ = writeln!(self.out, "    mov.{suffix} {dest}, {source};");
    }
}
