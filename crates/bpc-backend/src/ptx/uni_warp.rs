use crate::error::BackendError;
use crate::ptx::types::is_64;
use crate::ptx::uni::Uni;
use crate::ptx::uni_mem::scalar_load_op;
use crate::ptx::uni_prep::Space;
use crate::ptx::uni_simd_vec::{element_ty, raw_store_op, scratch};
use bpc_mir::MirVReg;
use bpc_typecheck::{Ty, VectorElement};
use std::fmt::Write;

impl Uni<'_> {
    fn warp_lane_address(&mut self, base: &str, elem_bytes: u64) -> String {
        let lane = self.new_r();
        let offset = self.new_rd();
        let address = self.new_rd();
        let _ = writeln!(self.out, "    mov.u32 {lane}, %laneid;");
        let _ = writeln!(self.out, "    cvt.u64.u32 {offset}, {lane};");
        if elem_bytes != 1 {
            let _ = writeln!(self.out, "    mul.lo.u64 {offset}, {offset}, {elem_bytes};");
        }
        let _ = writeln!(self.out, "    add.u64 {address}, {base}, {offset};");
        address
    }

    fn load_warp_lane(
        &mut self,
        element: VectorElement,
        space: Space,
        base: &str,
    ) -> Result<String, BackendError> {
        let elem_ty = element_ty(element);
        let address = self.warp_lane_address(base, element.size());
        let target = scratch(self, &elem_ty);
        let load_op = scalar_load_op(&elem_ty)?;
        self.load_simd_lane(space, &address, 0, load_op, &target);
        Ok(target)
    }

    fn load_warp_lane_bits(&mut self, elem_bytes: u64, space: Space, base: &str) -> String {
        let address = self.warp_lane_address(base, elem_bytes);
        let target = if elem_bytes == 8 {
            self.new_rd()
        } else {
            self.new_r()
        };
        let op = raw_store_op(elem_bytes);
        let _ = writeln!(
            self.out,
            "    ld.{}.{op} {target}, [{address}];",
            space.name()
        );
        target
    }

    pub(super) fn emit_simd_movemask_warp(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        element: VectorElement,
    ) {
        let elem_bytes = element.size();
        let target = self.reg_of(dest);
        let address = self.reg_of(left);
        let space = self.space_of(left);
        let raw = self.load_warp_lane_bits(elem_bytes, space, &address);
        let bit = self.new_r();
        let pred = self.new_p();
        let mask = self.new_r();
        let legacy = self.new_r();
        let shift = elem_bytes * 8 - 1;
        if elem_bytes == 8 {
            let wide = self.new_rd();
            let _ = writeln!(self.out, "    shr.u64 {wide}, {raw}, {shift};");
            let _ = writeln!(self.out, "    cvt.u32.u64 {bit}, {wide};");
        } else {
            let _ = writeln!(self.out, "    shr.u32 {bit}, {raw}, {shift};");
        }
        let _ = writeln!(self.out, "    setp.ne.u32 {pred}, {bit}, 0;");
        let _ = writeln!(self.out, "    vote.ballot.b32 {legacy}, {pred};");
        let _ = writeln!(
            self.out,
            "    vote.sync.ballot.b32 {mask}, {pred}, 0xffffffff;"
        );
        let _ = writeln!(self.out, "    cvt.u64.u32 {target}, {mask};");
    }

    pub(super) fn emit_simd_reduce_max_warp(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        element: VectorElement,
    ) -> Result<(), BackendError> {
        let elem_ty = element_ty(element);
        let elem_bytes = element.size();
        let target = self.reg_of(dest);
        let address = self.reg_of(left);
        let space = self.space_of(left);
        let mut current = self.load_warp_lane(element, space, &address)?;
        for delta in [16_u64, 8, 4, 2, 1] {
            let other = scratch(self, &elem_ty);
            if is_64(&elem_ty) {
                let low = self.new_r();
                let high = self.new_r();
                let low_next = self.new_r();
                let high_next = self.new_r();
                let _ = writeln!(self.out, "    mov.b64 {{{low}, {high}}}, {current};");
                let _ = writeln!(
                    self.out,
                    "    shfl.sync.down.b32 {low_next}, {low}, {delta}, 0x1f, 0xffffffff;"
                );
                let _ = writeln!(
                    self.out,
                    "    shfl.sync.down.b32 {high_next}, {high}, {delta}, 0x1f, 0xffffffff;"
                );
                let _ = writeln!(
                    self.out,
                    "    mov.b64 {other}, {{{low_next}, {high_next}}};"
                );
            } else {
                let _ = writeln!(
                    self.out,
                    "    shfl.sync.down.b32 {other}, {current}, {delta}, 0x1f, 0xffffffff;"
                );
            }
            let next = scratch(self, &elem_ty);
            self.emit_simd_max_lane(element, &current, &other, &next);
            current = next;
        }
        let _ = elem_bytes;
        self.move_simd_value(&elem_ty, &target, &current);
        if !matches!(elem_ty, Ty::F32 | Ty::F64) {
            crate::ptx::uni_prep::emit_narrow_normalize(&mut self.out, &elem_ty, &target);
        }
        Ok(())
    }

    pub(super) fn emit_parallel_batch(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let target = self.dest_reg(dest)?;
        let count = self.arg(args, 0)?;
        let workers = self.arg(args, 1)?;
        let _ = self.arg(args, 2)?;
        let _ = self.arg(args, 3)?;
        let _ = self.arg(args, 4)?;
        let lane = self.new_r();
        let tid = self.new_r();
        let warp = self.new_r();
        let slot = self.new_rd();
        let stride = self.new_rd();
        let fallback = self.new_rd();
        let accumulator = self.new_rd();
        let accumulator_init = self.new_rd();
        let predicate = self.new_p();
        let active = self.new_p();
        let done = self.new_p();
        let legacy_mask = self.new_r();
        let sync_mask = self.new_r();
        let zero = self.new_rd();
        let loop_label = self.new_label("pb_loop");
        let done_label = self.new_label("pb_done");
        let _ = writeln!(self.out, "    mov.u32 {lane}, %laneid;");
        let _ = writeln!(self.out, "    mov.u32 {tid}, %tid.x;");
        let _ = writeln!(self.out, "    shr.u32 {warp}, {tid}, 5;");
        let _ = writeln!(self.out, "    cvt.u64.u32 {slot}, {warp};");
        let _ = writeln!(self.out, "    shl.b64 {slot}, {slot}, 5;");
        let lane64 = self.new_rd();
        let _ = writeln!(self.out, "    cvt.u64.u32 {lane64}, {lane};");
        let _ = writeln!(self.out, "    add.u64 {slot}, {slot}, {lane64};");
        let _ = writeln!(self.out, "    shl.b64 {stride}, {workers}, 5;");
        let _ = writeln!(self.out, "    mov.b64 {fallback}, 32;");
        let _ = writeln!(self.out, "    setp.gt.s64 {predicate}, {workers}, 0;");
        let _ = writeln!(
            self.out,
            "    selp.b64 {stride}, {stride}, {fallback}, {predicate};"
        );
        let _ = writeln!(self.out, "    mov.b64 {zero}, 0;");
        let _ = writeln!(self.out, "    mov.b64 {accumulator_init}, 0;");
        let _ = writeln!(self.out, "    mov.b64 {accumulator}, {accumulator_init};");
        let _ = writeln!(self.out, "{loop_label}:");
        let _ = writeln!(self.out, "    setp.lt.s64 {active}, {slot}, {count};");
        let _ = writeln!(self.out, "    vote.ballot.b32 {legacy_mask}, {active};");
        let _ = writeln!(
            self.out,
            "    vote.sync.ballot.b32 {sync_mask}, {active}, 0xffffffff;"
        );
        let addend = self.new_rd();
        let _ = writeln!(self.out, "    setp.eq.u32 {done}, {sync_mask}, 0;");
        let _ = writeln!(self.out, "    @{done} bra {done_label};");
        let _ = writeln!(self.out, "    selp.b64 {addend}, {slot}, {zero}, {active};");
        let _ = writeln!(
            self.out,
            "    add.s64 {accumulator}, {accumulator}, {addend};"
        );
        let _ = writeln!(self.out, "    add.s64 {slot}, {slot}, {stride};");
        let _ = writeln!(self.out, "    bra {loop_label};");
        let _ = writeln!(self.out, "{done_label}:");
        for delta in [16_u64, 8, 4, 2, 1] {
            let low = self.new_r();
            let high = self.new_r();
            let low_next = self.new_r();
            let high_next = self.new_r();
            let other = self.new_rd();
            let _ = writeln!(self.out, "    mov.b64 {{{low}, {high}}}, {accumulator};");
            let _ = writeln!(
                self.out,
                "    shfl.sync.down.b32 {low_next}, {low}, {delta}, 0x1f, 0xffffffff;"
            );
            let _ = writeln!(
                self.out,
                "    shfl.sync.down.b32 {high_next}, {high}, {delta}, 0x1f, 0xffffffff;"
            );
            let _ = writeln!(
                self.out,
                "    mov.b64 {other}, {{{low_next}, {high_next}}};"
            );
            let _ = writeln!(
                self.out,
                "    add.s64 {accumulator}, {accumulator}, {other};"
            );
        }
        let _ = writeln!(self.out, "    mov.b64 {target}, {accumulator};");
        let _ = zero;
        Ok(())
    }
}
