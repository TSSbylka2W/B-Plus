use crate::error::BackendError;
use crate::ptx::uni::Uni;
use bpc_mir::MirVReg;
use std::fmt::Write;

impl Uni<'_> {
    pub(crate) fn emit_mem_copy(
        &mut self,
        dest: MirVReg,
        source: MirVReg,
        bytes: u64,
    ) -> Result<(), BackendError> {
        if bytes == 0 {
            return Ok(());
        }
        let dst_space = self.space_of(dest).name();
        let src_space = self.space_of(source).name();
        let dst = self.reg_of(dest);
        let src = self.reg_of(source);
        if bytes <= 64 {
            self.emit_copy_unrolled(&dst, &src, bytes, src_space, dst_space)?;
        } else {
            self.emit_copy_loop(&dst, &src, bytes, src_space, dst_space)?;
        }
        Ok(())
    }

    fn emit_copy_unrolled(
        &mut self,
        dst: &str,
        src: &str,
        bytes: u64,
        src_space: &str,
        dst_space: &str,
    ) -> Result<(), BackendError> {
        let mut offset = 0u64;
        while offset + 4 <= bytes {
            let word = self.new_r();
            let _ = writeln!(
                self.out,
                "    ld.{src_space}.u32 {word}, {};",
                addr_at(src, offset)
            );
            let _ = writeln!(
                self.out,
                "    st.{dst_space}.u32 {}, {word};",
                addr_at(dst, offset)
            );
            offset += 4;
        }
        while offset < bytes {
            let byte = self.new_r();
            let _ = writeln!(
                self.out,
                "    ld.{src_space}.u8 {byte}, {};",
                addr_at(src, offset)
            );
            let _ = writeln!(
                self.out,
                "    st.{dst_space}.u8 {}, {byte};",
                addr_at(dst, offset)
            );
            offset += 1;
        }
        Ok(())
    }

    fn emit_copy_loop(
        &mut self,
        dst: &str,
        src: &str,
        bytes: u64,
        src_space: &str,
        dst_space: &str,
    ) -> Result<(), BackendError> {
        let full = bytes & !3_u64;
        let word = self.new_r();
        let offset = self.new_rd();
        let from = self.new_rd();
        let to = self.new_rd();
        let pred = self.new_p();
        let label = self.new_label("copy");
        let _ = writeln!(self.out, "    mov.u64 {offset}, 0;");
        let _ = writeln!(self.out, "{label}:");
        let _ = writeln!(self.out, "    add.u64 {from}, {src}, {offset};");
        let _ = writeln!(self.out, "    ld.{src_space}.u32 {word}, [{from}];");
        let _ = writeln!(self.out, "    add.u64 {to}, {dst}, {offset};");
        let _ = writeln!(self.out, "    st.{dst_space}.u32 [{to}], {word};");
        let _ = writeln!(self.out, "    add.u64 {offset}, {offset}, 4;");
        let _ = writeln!(self.out, "    setp.lt.u64 {pred}, {offset}, {full};");
        let _ = writeln!(self.out, "    @{pred} bra {label};");
        let mut tail = full;
        while tail < bytes {
            let byte = self.new_r();
            let _ = writeln!(
                self.out,
                "    ld.{src_space}.u8 {byte}, {};",
                addr_at(src, tail)
            );
            let _ = writeln!(
                self.out,
                "    st.{dst_space}.u8 {}, {byte};",
                addr_at(dst, tail)
            );
            tail += 1;
        }
        Ok(())
    }

    pub(crate) fn emit_zero(
        &mut self,
        address: MirVReg,
        bytes: u64,
    ) -> Result<(), BackendError> {
        if bytes == 0 {
            return Ok(());
        }
        let space = self.space_of(address).name();
        let addr = self.reg_of(address);
        let zero = self.new_r();
        let _ = writeln!(self.out, "    mov.u32 {zero}, 0;");
        let full = bytes & !3_u64;
        if full > 64 {
            let offset = self.new_rd();
            let ptr = self.new_rd();
            let pred = self.new_p();
            let label = self.new_label("zero");
            let _ = writeln!(self.out, "    mov.u64 {offset}, 0;");
            let _ = writeln!(self.out, "{label}:");
            let _ = writeln!(self.out, "    add.u64 {ptr}, {addr}, {offset};");
            let _ = writeln!(self.out, "    st.{space}.u32 [{ptr}], {zero};");
            let _ = writeln!(self.out, "    add.u64 {offset}, {offset}, 4;");
            let _ = writeln!(self.out, "    setp.lt.u64 {pred}, {offset}, {full};");
            let _ = writeln!(self.out, "    @{pred} bra {label};");
        } else {
            let mut offset = 0u64;
            while offset < full {
                let _ = writeln!(
                    self.out,
                    "    st.{space}.u32 {}, {zero};",
                    addr_at(&addr, offset)
                );
                offset += 4;
            }
        }
        let mut offset = full;
        while offset < bytes {
            let _ = writeln!(
                self.out,
                "    st.{space}.u8 {}, {zero};",
                addr_at(&addr, offset)
            );
            offset += 1;
        }
        Ok(())
    }
}

pub(crate) fn addr_at(reg: &str, offset: u64) -> String {
    if offset == 0 {
        format!("[{reg}]")
    } else {
        format!("[{reg}+{offset}]")
    }
}
