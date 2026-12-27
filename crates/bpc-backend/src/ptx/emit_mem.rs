use crate::error::BackendError;
use crate::ptx::emit::FnEmit;
use crate::ptx::types::{reg, vreg_ty};
use bpc_mir::MirVReg;
use bpc_typecheck::{IntKind, Ty};
use std::fmt::Write;

impl FnEmit<'_> {
    pub(crate) fn emit_load(
        &mut self,
        dest: MirVReg,
        address: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let dest_ty = vreg_ty(self.function, dest);
        let target = reg(&dest_ty, dest.index());
        let addr = reg(&vreg_ty(self.function, address), address.index());
        let space = self.space_of(address);
        let op = load_type(ty).ok_or_else(|| {
            BackendError::new(format!(
                "kernel `{}`: load type {ty:?} is not supported by PTX",
                self.function.name
            ))
        })?;
        let _ = writeln!(self.out, "    ld.{space}.{op} {target}, [{addr}];");
        Ok(())
    }

    pub(crate) fn emit_store(
        &mut self,
        address: MirVReg,
        value: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let value_ty = vreg_ty(self.function, value);
        let source = reg(&value_ty, value.index());
        let addr = reg(&vreg_ty(self.function, address), address.index());
        let space = self.space_of(address);
        let op = store_type(ty).ok_or_else(|| {
            BackendError::new(format!(
                "kernel `{}`: store type {ty:?} is not supported by PTX",
                self.function.name
            ))
        })?;
        let _ = writeln!(self.out, "    st.{space}.{op} [{addr}], {source};");
        Ok(())
    }

    pub(crate) fn emit_mem_copy(
        &mut self,
        dest: MirVReg,
        source: MirVReg,
        bytes: u64,
    ) -> Result<(), BackendError> {
        if bytes == 0 {
            return Ok(());
        }
        let dst = reg(&vreg_ty(self.function, dest), dest.index());
        let src = reg(&vreg_ty(self.function, source), source.index());
        let dst_space = self.space_of(dest);
        let src_space = self.space_of(source);
        let word = self.tmp_r(0);
        let full = bytes & !3_u64;
        if full > 64 {
            self.emit_copy_loop(&dst, &src, full, src_space, dst_space, &word);
        } else {
            for offset in (0..full).step_by(4) {
                let _ = writeln!(
                    self.out,
                    "    ld.{src_space}.u32 {word}, {};",
                    addr_at(&src, offset)
                );
                let _ = writeln!(
                    self.out,
                    "    st.{dst_space}.u32 {}, {word};",
                    addr_at(&dst, offset)
                );
            }
        }
        for offset in full..bytes {
            let _ = writeln!(
                self.out,
                "    ld.{src_space}.u8 {word}, {};",
                addr_at(&src, offset)
            );
            let _ = writeln!(
                self.out,
                "    st.{dst_space}.u8 {}, {word};",
                addr_at(&dst, offset)
            );
        }
        Ok(())
    }

    fn emit_copy_loop(
        &mut self,
        dst: &str,
        src: &str,
        full: u64,
        src_space: &str,
        dst_space: &str,
        word: &str,
    ) {
        let off = self.tmp_rd(1);
        let from = self.tmp_rd(2);
        let to = self.tmp_rd(3);
        let label = self.next_label("Lmc");
        let _ = writeln!(self.out, "    mov.u64 {off}, 0;");
        let _ = writeln!(self.out, "{label}:");
        let _ = writeln!(self.out, "    add.u64 {from}, {src}, {off};");
        let _ = writeln!(self.out, "    add.u64 {to}, {dst}, {off};");
        let _ = writeln!(self.out, "    ld.{src_space}.u32 {word}, [{from}];");
        let _ = writeln!(self.out, "    st.{dst_space}.u32 [{to}], {word};");
        let _ = writeln!(self.out, "    add.u64 {off}, {off}, 4;");
        let _ = writeln!(self.out, "    setp.lt.u64 %p1, {off}, {full};");
        let _ = writeln!(self.out, "    @%p1 bra {label};");
    }

    pub(crate) fn emit_zero(&mut self, address: MirVReg, bytes: u64) -> Result<(), BackendError> {
        if bytes == 0 {
            return Ok(());
        }
        let addr = reg(&vreg_ty(self.function, address), address.index());
        let space = self.space_of(address);
        let zero = self.tmp_r(0);
        let _ = writeln!(self.out, "    mov.u32 {zero}, 0;");
        let full = bytes & !3_u64;
        if full > 64 {
            let off = self.tmp_rd(1);
            let ptr = self.tmp_rd(2);
            let label = self.next_label("Lz");
            let _ = writeln!(self.out, "    mov.u64 {off}, 0;");
            let _ = writeln!(self.out, "{label}:");
            let _ = writeln!(self.out, "    add.u64 {ptr}, {addr}, {off};");
            let _ = writeln!(self.out, "    st.{space}.u32 [{ptr}], {zero};");
            let _ = writeln!(self.out, "    add.u64 {off}, {off}, 4;");
            let _ = writeln!(self.out, "    setp.lt.u64 %p1, {off}, {full};");
            let _ = writeln!(self.out, "    @%p1 bra {label};");
        } else {
            for offset in (0..full).step_by(4) {
                let _ = writeln!(
                    self.out,
                    "    st.{space}.u32 {}, {zero};",
                    addr_at(&addr, offset)
                );
            }
        }
        for offset in full..bytes {
            let _ = writeln!(
                self.out,
                "    st.{space}.u8 {}, {zero};",
                addr_at(&addr, offset)
            );
        }
        Ok(())
    }
}

fn addr_at(reg: &str, offset: u64) -> String {
    if offset == 0 {
        format!("[{reg}]")
    } else {
        format!("[{reg}+{offset}]")
    }
}

fn load_type(ty: &Ty) -> Option<&'static str> {
    match ty {
        Ty::F32 => Some("f32"),
        Ty::F64 => Some("f64"),
        Ty::Bool => Some("u8"),
        Ty::Int(kind) => match kind {
            IntKind::I8 => Some("s8"),
            IntKind::U8 => Some("u8"),
            IntKind::I16 => Some("s16"),
            IntKind::U16 => Some("u16"),
            IntKind::I32 => Some("s32"),
            IntKind::U32 => Some("u32"),
            IntKind::I64 | IntKind::U64 => Some("u64"),
            IntKind::BeU16 | IntKind::BeU32 | IntKind::BeU64 => None,
        },
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::String | Ty::Null => Some("u64"),
        _ => None,
    }
}

fn store_type(ty: &Ty) -> Option<&'static str> {
    match ty {
        Ty::F32 => Some("f32"),
        Ty::F64 => Some("f64"),
        Ty::Bool => Some("u8"),
        Ty::Int(kind) => match kind {
            IntKind::I8 | IntKind::U8 => Some("u8"),
            IntKind::I16 | IntKind::U16 => Some("u16"),
            IntKind::I32 | IntKind::U32 => Some("u32"),
            IntKind::I64 | IntKind::U64 => Some("u64"),
            IntKind::BeU16 | IntKind::BeU32 | IntKind::BeU64 => None,
        },
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::String | Ty::Null => Some("u64"),
        _ => None,
    }
}
