use crate::error::BackendError;
use crate::ptx::types::is_64;
use crate::ptx::uni::Uni;
use crate::ptx::uni_mem::{scalar_load_op, scalar_store_op};
use crate::ptx::uni_prep::emit_narrow_normalize;
use bpc_mir::{MirVReg, VectorSimdKind};
use bpc_typecheck::{IntKind, Ty, VectorElement};
use std::fmt::Write;

fn element_ty(element: VectorElement) -> Ty {
    match element {
        VectorElement::F32 => Ty::F32,
        VectorElement::F64 => Ty::F64,
        VectorElement::Int(kind) => Ty::Int(kind),
    }
}

fn scratch(uni: &mut Uni<'_>, ty: &Ty) -> String {
    match ty {
        Ty::F32 => uni.new_f(),
        Ty::F64 => uni.new_fd(),
        _ if is_64(ty) => uni.new_rd(),
        _ => uni.new_r(),
    }
}

fn offset_at(reg: &str, offset: u64) -> String {
    if offset == 0 {
        format!("[{reg}]")
    } else {
        format!("[{reg}+{offset}]")
    }
}

impl Uni<'_> {
    fn be_space(&self, address: MirVReg) -> (&'static str, String) {
        (self.space_of(address).name(), self.reg_of(address))
    }

    pub fn emit_load_be(
        &mut self,
        dest: MirVReg,
        address: MirVReg,
        kind: IntKind,
    ) -> Result<(), BackendError> {
        let (space, addr) = self.be_space(address);
        let target = self.reg_of(dest);
        match kind.bits() {
            16 => {
                let hi = self.new_r();
                let lo = self.new_r();
                let _ = writeln!(self.out, "    ld.{space}.u16 {target}, [{addr}];");
                let _ = writeln!(self.out, "    and.b32 {lo}, {target}, 0x00FF;");
                let _ = writeln!(self.out, "    shl.b32 {lo}, {lo}, 8;");
                let _ = writeln!(self.out, "    shr.u32 {hi}, {target}, 8;");
                let _ = writeln!(self.out, "    or.b32 {target}, {lo}, {hi};");
            }
            32 => {
                let _ = writeln!(self.out, "    ld.{space}.u32 {target}, [{addr}];");
                let _ = writeln!(self.out, "    prmt.b32 {target}, {target}, 0, 0x0123;");
            }
            64 => {
                let _ = writeln!(self.out, "    ld.{space}.u64 {target}, [{addr}];");
                let lo = self.new_r();
                let hi = self.new_r();
                let _ = writeln!(self.out, "    mov.b64 {{{lo}, {hi}}}, {target};");
                let _ = writeln!(self.out, "    prmt.b32 {lo}, {lo}, 0, 0x0123;");
                let _ = writeln!(self.out, "    prmt.b32 {hi}, {hi}, 0, 0x0123;");
                let _ = writeln!(self.out, "    mov.b64 {target}, {{{hi}, {lo}}};");
            }
            other => {
                return Err(BackendError::new(format!(
                    "unsupported big-endian load width {other} in PTX"
                )));
            }
        }
        Ok(())
    }

    pub fn emit_store_be(
        &mut self,
        address: MirVReg,
        value: MirVReg,
        kind: IntKind,
    ) -> Result<(), BackendError> {
        let (space, addr) = self.be_space(address);
        let source = self.reg_of(value);
        match kind.bits() {
            16 => {
                let lo = self.new_r();
                let hi = self.new_r();
                let out = self.new_r();
                let _ = writeln!(self.out, "    and.b32 {lo}, {source}, 0x00FF;");
                let _ = writeln!(self.out, "    shl.b32 {lo}, {lo}, 8;");
                let _ = writeln!(self.out, "    shr.u32 {hi}, {source}, 8;");
                let _ = writeln!(self.out, "    or.b32 {out}, {lo}, {hi};");
                let _ = writeln!(self.out, "    st.{space}.u16 [{addr}], {out};");
            }
            32 => {
                let out = self.new_r();
                let _ = writeln!(self.out, "    prmt.b32 {out}, {source}, 0, 0x0123;");
                let _ = writeln!(self.out, "    st.{space}.u32 [{addr}], {out};");
            }
            64 => {
                let lo = self.new_r();
                let hi = self.new_r();
                let out = self.new_rd();
                let _ = writeln!(self.out, "    mov.b64 {{{lo}, {hi}}}, {source};");
                let _ = writeln!(self.out, "    prmt.b32 {lo}, {lo}, 0, 0x0123;");
                let _ = writeln!(self.out, "    prmt.b32 {hi}, {hi}, 0, 0x0123;");
                let _ = writeln!(self.out, "    mov.b64 {out}, {{{hi}, {lo}}};");
                let _ = writeln!(self.out, "    st.{space}.u64 [{addr}], {out};");
            }
            other => {
                return Err(BackendError::new(format!(
                    "unsupported big-endian store width {other} in PTX"
                )));
            }
        }
        Ok(())
    }

    pub fn emit_scan_eq(
        &mut self,
        dest: MirVReg,
        source: MirVReg,
        byte: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let width = scan_width(ty)?;
        let (space, src) = self.be_space(source);
        let target = self.reg_of(dest);
        let byte_reg = self.byte_source(byte);
        let data = self.new_r();
        let pred = self.new_p();
        let out_bit = self.new_rd();
        let _ = writeln!(self.out, "    mov.b64 {target}, 0;");
        for lane in 0..width {
            let _ = writeln!(
                self.out,
                "    ld.{space}.u8 {data}, {};",
                offset_at(&src, lane as u64)
            );
            let _ = writeln!(self.out, "    setp.eq.u32 {pred}, {data}, {byte_reg};");
            let bit = 1_u64 << lane;
            let _ = writeln!(self.out, "    mov.u64 {out_bit}, {bit};");
            let _ = writeln!(
                self.out,
                "    @{pred} or.b64 {target}, {target}, {out_bit};"
            );
        }
        Ok(())
    }

    fn byte_source(&mut self, byte: MirVReg) -> String {
        let reg = self.reg_of(byte);
        let ty = self.vty(byte);
        let low = self.new_r();
        if is_64(&ty) {
            let _ = writeln!(self.out, "    cvt.u32.u64 {low}, {reg};");
            let _ = writeln!(self.out, "    and.b32 {low}, {low}, 255;");
        } else {
            let _ = writeln!(self.out, "    and.b32 {low}, {reg}, 255;");
        }
        low
    }

    pub fn emit_shuffle_lut(
        &mut self,
        dest: MirVReg,
        data: MirVReg,
        table: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let width = scan_width(ty)?;
        let (data_space, data_reg) = self.be_space(data);
        let (table_space, table_reg) = self.be_space(table);
        let (dest_space, dest_reg) = self.be_space(dest);
        for lane in 0..width {
            let data_byte = self.new_r();
            let low = self.new_r();
            let base = self.new_r();
            let slot = self.new_r();
            let slot64 = self.new_rd();
            let addr = self.new_rd();
            let lookup = self.new_r();
            let high = self.new_r();
            let pred = self.new_p();
            let result = self.new_r();
            let lane_value = u32::try_from(lane).unwrap_or(u32::MAX);
            let base_value = lane_value & !0x0F;
            let _ = writeln!(
                self.out,
                "    ld.{data_space}.u8 {data_byte}, {};",
                offset_at(&data_reg, lane as u64)
            );
            let _ = writeln!(self.out, "    and.b32 {low}, {data_byte}, 15;");
            let _ = writeln!(self.out, "    mov.u32 {base}, {base_value};");
            let _ = writeln!(self.out, "    or.b32 {slot}, {base}, {low};");
            let _ = writeln!(self.out, "    cvt.u64.u32 {slot64}, {slot};");
            let _ = writeln!(self.out, "    add.u64 {addr}, {table_reg}, {slot64};");
            let _ = writeln!(self.out, "    ld.{table_space}.u8 {lookup}, [{addr}];");
            let _ = writeln!(self.out, "    and.b32 {high}, {data_byte}, 128;");
            let _ = writeln!(self.out, "    setp.ne.u32 {pred}, {high}, 0;");
            let _ = writeln!(self.out, "    selp.u32 {result}, 0, {lookup}, {pred};");
            let _ = writeln!(
                self.out,
                "    st.{dest_space}.u8 {}, {result};",
                offset_at(&dest_reg, lane as u64)
            );
        }
        Ok(())
    }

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
            let _ = writeln!(
                self.out,
                "    ld.{}.{load_op} {lhs}, {};",
                left_space.name(),
                offset_at(&left_reg, offset)
            );
            let _ = writeln!(
                self.out,
                "    ld.{}.{load_op} {rhs}, {};",
                right_space.name(),
                offset_at(&right_reg, offset)
            );
            self.simd_lane(kind, element, &elem_ty, &lhs, &rhs, &result)?;
            let _ = writeln!(
                self.out,
                "    st.{}.{store_op} {}, {result};",
                dest_space.name(),
                offset_at(&dest_reg, offset)
            );
        }
        Ok(())
    }

    fn simd_lane(
        &mut self,
        kind: VectorSimdKind,
        element: VectorElement,
        elem_ty: &Ty,
        lhs: &str,
        rhs: &str,
        result: &str,
    ) -> Result<(), BackendError> {
        match kind {
            VectorSimdKind::Max => {
                if matches!(elem_ty, Ty::F32) {
                    let _ = writeln!(self.out, "    max.f32 {result}, {lhs}, {rhs};");
                } else if matches!(elem_ty, Ty::F64) {
                    let _ = writeln!(self.out, "    max.f64 {result}, {lhs}, {rhs};");
                } else if is_64(elem_ty) {
                    let op = if signed_element(element) {
                        "max.s64"
                    } else {
                        "max.u64"
                    };
                    let _ = writeln!(self.out, "    {op} {result}, {lhs}, {rhs};");
                } else {
                    let op = if signed_element(element) {
                        "max.s32"
                    } else {
                        "max.u32"
                    };
                    let _ = writeln!(self.out, "    {op} {result}, {lhs}, {rhs};");
                    emit_narrow_normalize(&mut self.out, elem_ty, result);
                }
            }
            VectorSimdKind::SaturatingAdd => {
                let _ = writeln!(self.out, "    add.u32 {result}, {lhs}, {rhs};");
                let _ = writeln!(self.out, "    min.u32 {result}, {result}, 255;");
            }
            VectorSimdKind::SaturatingSubtract => {
                let pred = self.new_p();
                let diff = self.new_r();
                let zero = self.new_r();
                let _ = writeln!(self.out, "    setp.lt.u32 {pred}, {lhs}, {rhs};");
                let _ = writeln!(self.out, "    sub.u32 {diff}, {lhs}, {rhs};");
                let _ = writeln!(self.out, "    mov.u32 {zero}, 0;");
                let _ = writeln!(self.out, "    selp.u32 {result}, {zero}, {diff}, {pred};");
            }
            VectorSimdKind::GaloisAdd | VectorSimdKind::GaloisSubtract => {
                if !matches!(elem_ty, Ty::Int(IntKind::U32 | IntKind::I32)) {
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
            }
        }
        Ok(())
    }
}

fn signed_element(element: VectorElement) -> bool {
    matches!(
        element,
        VectorElement::Int(IntKind::I8 | IntKind::I16 | IntKind::I32 | IntKind::I64)
    )
}

fn scan_width(ty: &Ty) -> Result<usize, BackendError> {
    match ty.fixed_bytes() {
        Some(16) => Ok(16),
        Some(32) => Ok(32),
        _ => Err(BackendError::new(
            "PTX scanner operation requires 16 or 32 bytes",
        )),
    }
}
