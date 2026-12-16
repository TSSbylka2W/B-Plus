use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{AluOp, Cond, Mem, Reg, Xmm};
use bpc_mir::MirVReg;
use bpc_typecheck::{IntKind, Ty};

impl Emitter<'_> {
    pub(super) fn emit_load_typed(
        &mut self,
        dest: MirVReg,
        address: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        self.load(address)?;
        self.load_from_mem(Reg::Rax, Mem::new(Reg::Rax, 0), ty);
        self.store(dest)
    }

    pub(super) fn emit_store_typed(
        &mut self,
        address: MirVReg,
        value: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        self.load_into(address, Reg::R10)?;
        self.load(value)?;
        self.store_to_mem(Mem::new(Reg::R10, 0), Reg::Rax, ty);
        Ok(())
    }

    pub(super) fn emit_load_be(
        &mut self,
        dest: MirVReg,
        address: MirVReg,
        kind: IntKind,
    ) -> Result<(), BackendError> {
        self.emit_load_typed(dest, address, &Ty::Int(kind))
    }

    pub(super) fn emit_store_be(
        &mut self,
        address: MirVReg,
        value: MirVReg,
        kind: IntKind,
    ) -> Result<(), BackendError> {
        self.emit_store_typed(address, value, &Ty::Int(kind))
    }

    fn load_from_mem(&mut self, dest: Reg, mem: Mem, ty: &Ty) {
        match ty {
            Ty::Int(IntKind::I8) => self.asm.movsx8_mem(dest, mem),
            Ty::Int(IntKind::U8) | Ty::Bool => self.asm.movzx8_mem(dest, mem),
            Ty::Int(IntKind::I16) => self.asm.movsx16_mem(dest, mem),
            Ty::Int(IntKind::U16) => self.asm.movzx16_mem(dest, mem),
            Ty::Int(IntKind::BeU16) => {
                self.asm.movzx16_mem(dest, mem);
                self.asm.rol16_8(dest);
            }
            Ty::Int(IntKind::I32) => self.asm.movsxd_mem(dest, mem),
            Ty::Int(IntKind::U32) => self.asm.mov32_mem(dest, mem),
            Ty::F32 => {
                self.asm.mov32_mem(dest, mem);
                self.asm.movq_xmm(Xmm::X0, dest);
                self.asm.cvtss2sd(Xmm::X0, Xmm::X0);
                self.asm.movq_gp(dest, Xmm::X0);
            }
            Ty::Int(IntKind::BeU32) => {
                self.asm.mov32_mem(dest, mem);
                self.asm.bswap32(dest);
            }
            Ty::Int(IntKind::BeU64) => {
                self.asm.mov_reg_mem(dest, mem);
                self.asm.bswap64(dest);
            }
            _ => self.asm.mov_reg_mem(dest, mem),
        }
    }

    fn store_to_mem(&mut self, mem: Mem, source: Reg, ty: &Ty) {
        match ty {
            Ty::Int(IntKind::I8 | IntKind::U8) | Ty::Bool => {
                self.asm.mov_mem_reg8(mem, source);
            }
            Ty::Int(IntKind::I16 | IntKind::U16) => self.asm.mov_mem_reg16(mem, source),
            Ty::Int(IntKind::BeU16) => {
                self.asm.rol16_8(source);
                self.asm.mov_mem_reg16(mem, source);
            }
            Ty::Int(IntKind::I32 | IntKind::U32) => {
                self.asm.mov_mem_reg32(mem, source);
            }
            Ty::F32 => {
                self.asm.movq_xmm(Xmm::X0, source);
                self.asm.cvtsd2ss(Xmm::X0, Xmm::X0);
                self.asm.movq_gp(source, Xmm::X0);
                self.asm.mov_mem_reg32(mem, source);
            }
            Ty::Int(IntKind::BeU32) => {
                self.asm.bswap32(source);
                self.asm.mov_mem_reg32(mem, source);
            }
            Ty::Int(IntKind::BeU64) => {
                self.asm.bswap64(source);
                self.asm.mov_mem_reg(mem, source);
            }
            _ => self.asm.mov_mem_reg(mem, source),
        }
    }

    pub(super) fn emit_mem_copy(
        &mut self,
        dest: MirVReg,
        source: MirVReg,
        bytes: u64,
    ) -> Result<(), BackendError> {
        self.load_into(dest, Reg::R10)?;
        self.load_into(source, Reg::R11)?;
        self.asm.mov_imm64(Reg::Rcx, bytes);
        let loop_label = self.asm.label();
        let done_label = self.asm.label();
        self.asm.bind(loop_label);
        self.asm.test(Reg::Rcx, Reg::Rcx);
        self.asm.jump_if(Cond::Equal, done_label);
        self.asm.movzx8_mem(Reg::Rax, Mem::new(Reg::R11, 0));
        self.asm.mov_mem_reg8(Mem::new(Reg::R10, 0), Reg::Rax);
        self.asm.alu_imm32(AluOp::Add, Reg::R10, 1);
        self.asm.alu_imm32(AluOp::Add, Reg::R11, 1);
        self.asm.alu_imm32(AluOp::Subtract, Reg::Rcx, 1);
        self.asm.jump(loop_label);
        self.asm.bind(done_label);
        Ok(())
    }

    pub(super) fn emit_zero(&mut self, address: MirVReg, bytes: u64) -> Result<(), BackendError> {
        self.load_into(address, Reg::R10)?;
        self.asm.mov_imm64(Reg::Rax, 0);
        self.asm.mov_imm64(Reg::Rcx, bytes);
        let loop_label = self.asm.label();
        let done_label = self.asm.label();
        self.asm.bind(loop_label);
        self.asm.test(Reg::Rcx, Reg::Rcx);
        self.asm.jump_if(Cond::Equal, done_label);
        self.asm.mov_mem_reg8(Mem::new(Reg::R10, 0), Reg::Rax);
        self.asm.alu_imm32(AluOp::Add, Reg::R10, 1);
        self.asm.alu_imm32(AluOp::Subtract, Reg::Rcx, 1);
        self.asm.jump(loop_label);
        self.asm.bind(done_label);
        Ok(())
    }
}
