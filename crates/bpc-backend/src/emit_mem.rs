use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{AluOp, Cond, Mem, Reg};
use bpc_mir::{MirSlotId, MirVReg};

impl Emitter<'_> {
    pub(super) fn load_into(&mut self, reg: MirVReg, dest: Reg) -> Result<(), BackendError> {
        if let Some(value) = self.known_const(reg) {
            self.asm.mov_imm64(dest, value.cast_unsigned());
            return Ok(());
        }
        if let Some(source) = self.alloc_regs.get(reg.index()).copied().flatten() {
            if source != dest {
                self.asm.mov_reg(dest, source);
            }
            return Ok(());
        }
        let mem = vreg_mem(reg)?;
        self.asm.mov_reg_mem(dest, mem);
        Ok(())
    }

    pub(super) fn load(&mut self, reg: MirVReg) -> Result<(), BackendError> {
        self.load_into(reg, Reg::Rax)
    }

    pub(super) fn store(&mut self, reg: MirVReg) -> Result<(), BackendError> {
        self.store_from(reg, Reg::Rax)
    }

    pub(super) fn store_from(&mut self, reg: MirVReg, source: Reg) -> Result<(), BackendError> {
        if let Some(dest) = self.alloc_regs.get(reg.index()).copied().flatten() {
            if dest != source {
                self.asm.mov_reg(dest, source);
            }
            return Ok(());
        }
        let mem = vreg_mem(reg)?;
        self.asm.mov_mem_reg(mem, source);
        Ok(())
    }

    pub(super) fn emit_func_addr(
        &mut self,
        dest: MirVReg,
        function: bpc_hir::FunctionId,
    ) -> Result<(), BackendError> {
        let label = self
            .layout
            .code_label(function)
            .ok_or_else(|| BackendError::new("unknown function reference"))?;
        self.asm.lea_rip(Reg::Rax, label);
        self.store(dest)
    }

    pub(super) fn emit_global_addr(
        &mut self,
        dest: MirVReg,
        global: bpc_hir::GlobalId,
    ) -> Result<(), BackendError> {
        let label = self
            .layout
            .global_label(global)
            .ok_or_else(|| BackendError::new("unknown global"))?;
        self.asm.lea_rip(Reg::Rax, label);
        self.store(dest)
    }

    pub(super) fn emit_slot_addr(
        &mut self,
        dest: MirVReg,
        slot: MirSlotId,
    ) -> Result<(), BackendError> {
        let disp = self
            .slots
            .get(slot.index())
            .copied()
            .ok_or_else(|| BackendError::new("unknown MIR slot"))?;
        self.asm.lea(Reg::Rax, Mem::new(Reg::Rbp, disp));
        self.store(dest)
    }

    pub(super) fn emit_call(
        &mut self,
        dest: Option<MirVReg>,
        callee: MirVReg,
        args: &[MirVReg],
        sret: Option<MirVReg>,
    ) -> Result<(), BackendError> {
        if sret.is_none()
            && let Some(kind) = self.builtin_target(callee)
            && self.emit_inline_builtin(dest, args, kind)?
        {
            return Ok(());
        }
        let extra = usize::from(sret.is_some());
        if args.len().saturating_add(extra) > self.abi.param_regs.len() {
            return Err(BackendError::new(
                "native backend supports too many call arguments",
            ));
        }
        for (index, arg) in args.iter().enumerate() {
            let register = self
                .abi
                .param_regs
                .get(index)
                .ok_or_else(|| BackendError::new("too many call arguments"))?;
            self.load_into(*arg, *register)?;
        }
        if let Some(sret) = sret {
            let register = self
                .abi
                .param_regs
                .get(args.len())
                .ok_or_else(|| BackendError::new("too many call arguments"))?;
            self.load_into(sret, *register)?;
        }
        if let Some(label) = self
            .func_targets
            .get(callee.index())
            .copied()
            .flatten()
            .and_then(|function| self.layout.code_label(function))
        {
            self.asm.call_label(label);
        } else {
            self.load_into(callee, Reg::R11)?;
            self.asm.call_reg(Reg::R11);
        }
        if let Some(dest) = dest {
            self.store(dest)?;
        }
        Ok(())
    }

    pub(super) fn emit_bounds_check(
        &mut self,
        index: MirVReg,
        length: MirVReg,
    ) -> Result<(), BackendError> {
        self.load(index)?;
        self.load_into(length, Reg::R10)?;
        self.asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::R10);
        let ok = self.asm.label();
        self.asm.jump_if(Cond::Below, ok);
        let abort = self.layout.abort();
        self.asm.call_label(abort);
        self.asm.bind(ok);
        Ok(())
    }

    pub(super) fn add_constant(&mut self, bytes: i64) {
        if let Ok(value) = i32::try_from(bytes) {
            self.asm.alu_imm32(AluOp::Add, Reg::Rax, value);
        } else {
            self.asm.mov_imm64(Reg::Rcx, bytes.cast_unsigned());
            self.asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rcx);
        }
    }
}

pub fn vreg_mem(reg: MirVReg) -> Result<Mem, BackendError> {
    let offset = reg
        .index()
        .checked_add(1)
        .and_then(|value| value.checked_mul(8))
        .ok_or_else(|| BackendError::new("vreg frame offset overflow"))?;
    i32::try_from(offset)
        .ok()
        .and_then(i32::checked_neg)
        .map(|disp| Mem::new(Reg::Rbp, disp))
        .ok_or_else(|| BackendError::new("frame offset overflow"))
}
