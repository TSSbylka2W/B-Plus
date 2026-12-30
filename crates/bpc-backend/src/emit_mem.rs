use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{AluOp, Cond, Mem, Reg};
use bpc_mir::{MirSlotId, MirVReg};

impl Emitter<'_> {
    pub(super) fn load_into(&mut self, reg: MirVReg, dest: Reg) -> Result<(), BackendError> {
        if let Some(desc) = self.desc_of(reg) {
            return self.materialize_desc(desc, dest);
        }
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

    pub(super) fn emit_params(&mut self) -> Result<(), BackendError> {
        let params = self.function.params.clone();
        let staged = params.iter().chain(self.function.sret.iter()).any(|param| {
            matches!(
                self.alloc_regs.get(param.index()).copied().flatten(),
                Some(Reg::Rdx | Reg::R8 | Reg::R9)
            )
        });
        if staged {
            self.asm.mov_reg(Reg::Rax, Reg::Rdx);
            self.asm.mov_reg(Reg::R10, Reg::R8);
            self.asm.mov_reg(Reg::R11, Reg::R9);
        }
        let source = |register: Reg| match (staged, register) {
            (true, Reg::Rdx) => Reg::Rax,
            (true, Reg::R8) => Reg::R10,
            (true, Reg::R9) => Reg::R11,
            _ => register,
        };
        for (index, param) in params.iter().enumerate() {
            if let Some(register) = self.abi.param_regs.get(index) {
                self.store_from(*param, source(*register))?;
            } else {
                let mem = self.stack_param_mem(index)?;
                self.asm.mov_reg_mem(Reg::Rax, mem);
                self.store(*param)?;
            }
        }
        if let Some(sret) = self.function.sret {
            if let Some(register) = self.abi.param_regs.get(params.len()) {
                self.store_from(sret, source(*register))?;
            } else {
                let mem = self.stack_param_mem(params.len())?;
                self.asm.mov_reg_mem(Reg::Rax, mem);
                self.store(sret)?;
            }
        }
        Ok(())
    }

    fn stack_param_mem(&self, index: usize) -> Result<Mem, BackendError> {
        let slot = index
            .checked_sub(self.abi.param_regs.len())
            .ok_or_else(|| BackendError::new("invalid stack parameter index"))?;
        let shadow = if self.abi.shadow { 32_i32 } else { 0 };
        let offset = i32::try_from(slot)
            .ok()
            .and_then(|slot| slot.checked_mul(8))
            .and_then(|bytes| bytes.checked_add(shadow))
            .and_then(|bytes| bytes.checked_add(16))
            .ok_or_else(|| BackendError::new("stack parameter offset overflow"))?;
        Ok(Mem::new(Reg::Rbp, offset))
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

    pub(super) fn emit_prefetch(
        &mut self,
        address: MirVReg,
        locality: u8,
    ) -> Result<(), BackendError> {
        let mem = self.address_mem(address)?;
        self.asm.prefetch_mem(mem, locality == 3);
        Ok(())
    }

    pub(super) fn emit_bounds_check(
        &mut self,
        index: MirVReg,
        length: MirVReg,
    ) -> Result<(), BackendError> {
        if !crate::emit_proof::bounds_check_required(
            self.range_of(index),
            self.range_of(length),
        ) {
            return Ok(());
        }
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
