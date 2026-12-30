use crate::error::BackendError;
use crate::ptx::types::is_64;
use crate::ptx::uni::Uni;
use bpc_mir::MirVReg;
use bpc_typecheck::{IntKind, Ty};
use std::fmt::Write;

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
