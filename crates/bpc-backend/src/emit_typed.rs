use crate::emit::Emitter;
use crate::emit_addr::DescBase;
use crate::emit_block::BlockTarget;
use crate::error::BackendError;
use crate::x64::{AluOp, Cond, Mem, Reg, Xmm};
use bpc_mir::MirVReg;
use bpc_typecheck::{IntKind, Ty};

const BLOCK_UNROLL_LIMIT: u64 = 64;

impl Emitter<'_> {
    pub(super) fn emit_load_typed(
        &mut self,
        dest: MirVReg,
        address: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let target = self
            .alloc_regs
            .get(dest.index())
            .copied()
            .flatten()
            .unwrap_or(Reg::Rax);
        let mem = self.address_mem(address)?;
        self.load_from_mem(target, mem, ty);
        self.store_from(dest, target)
    }

    pub(super) fn emit_store_typed(
        &mut self,
        address: MirVReg,
        value: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let direct = if store_preserves_source(ty) {
            self.plain_alloc_source(value)
        } else {
            None
        };
        if let Some(desc) = self.desc_of(address) {
            let mem = self.materialize_mem(desc)?;
            let source = self.store_source(value, direct)?;
            self.store_to_mem(mem, source, ty);
        } else {
            self.load_into(address, Reg::R10)?;
            let source = self.store_source(value, direct)?;
            self.store_to_mem(Mem::new(Reg::R10, 0), source, ty);
        }
        Ok(())
    }

    fn store_source(&mut self, value: MirVReg, direct: Option<Reg>) -> Result<Reg, BackendError> {
        if let Some(source) = direct {
            return Ok(source);
        }
        self.load(value)?;
        Ok(Reg::Rax)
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
        if bytes == 0 {
            return Ok(());
        }
        if bytes <= BLOCK_UNROLL_LIMIT {
            let count =
                u32::try_from(bytes).map_err(|_| BackendError::new("copy size overflow"))?;
            let count =
                i32::try_from(count).map_err(|_| BackendError::new("copy size overflow"))?;
            return self.emit_small_copy(dest, source, count);
        }
        self.load_into(dest, Reg::R10)?;
        self.load_into(source, Reg::R11)?;
        let chunks = bytes / 8;
        let tail = (bytes % 8) as i32;
        self.asm.mov_imm64(Reg::Rcx, chunks);
        let loop_label = self.asm.label();
        self.asm.bind(loop_label);
        self.asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::R11, 0));
        self.asm.mov_mem_reg(Mem::new(Reg::R10, 0), Reg::Rax);
        self.asm.alu_imm32(AluOp::Add, Reg::R10, 8);
        self.asm.alu_imm32(AluOp::Add, Reg::R11, 8);
        self.asm.alu_imm32(AluOp::Subtract, Reg::Rcx, 1);
        self.asm.test(Reg::Rcx, Reg::Rcx);
        self.asm.jump_if(Cond::NotEqual, loop_label);
        if tail > 0 {
            self.copy_block(
                BlockTarget::Register(Reg::R10),
                BlockTarget::Register(Reg::R11),
                tail,
            )?;
        }
        Ok(())
    }

    fn emit_small_copy(
        &mut self,
        dest: MirVReg,
        source: MirVReg,
        count: i32,
    ) -> Result<(), BackendError> {
        if count == 32
            && self.vec_avx
            && let Some(disp) = self.vec_slot_disp(source)
            && let Some(reg) = self.cached_vec(disp)
        {
            let target = if let Some(BlockTarget::Memory(mem)) = self.block_target(dest) {
                mem
            } else {
                self.load_into(dest, Reg::R10)?;
                Mem::new(Reg::R10, 0)
            };
            self.asm.avx_movdqu_store(target, reg);
            return Ok(());
        }
        let dest_target = self.block_target(dest);
        let source_target = self.block_target(source);
        match (dest_target, source_target) {
            (Some(dest_target), Some(source_target)) => {
                self.copy_block(dest_target, source_target, count)
            }
            (Some(dest_target), None) => {
                self.load_into(source, Reg::R11)?;
                self.copy_block(dest_target, BlockTarget::Register(Reg::R11), count)
            }
            (None, Some(source_target)) => {
                self.load_into(dest, Reg::R10)?;
                self.copy_block(BlockTarget::Register(Reg::R10), source_target, count)
            }
            (None, None) => {
                self.load_into(dest, Reg::R10)?;
                self.load_into(source, Reg::R11)?;
                self.copy_block(
                    BlockTarget::Register(Reg::R10),
                    BlockTarget::Register(Reg::R11),
                    count,
                )
            }
        }
    }

    pub(super) fn emit_zero(&mut self, address: MirVReg, bytes: u64) -> Result<(), BackendError> {
        if bytes == 0 {
            return Ok(());
        }
        self.asm.zero_reg(Reg::Rax);
        if bytes <= BLOCK_UNROLL_LIMIT {
            let count =
                u32::try_from(bytes).map_err(|_| BackendError::new("zero size overflow"))?;
            let count =
                i32::try_from(count).map_err(|_| BackendError::new("zero size overflow"))?;
            if let Some(target) = self.block_target(address) {
                return self.zero_block(target, count);
            }
            self.load_into(address, Reg::R10)?;
            return self.zero_block(BlockTarget::Register(Reg::R10), count);
        }
        self.load_into(address, Reg::R10)?;
        let chunks = bytes / 8;
        let tail = (bytes % 8) as i32;
        self.asm.mov_imm64(Reg::Rcx, chunks);
        let loop_label = self.asm.label();
        self.asm.bind(loop_label);
        self.asm.mov_mem_reg(Mem::new(Reg::R10, 0), Reg::Rax);
        self.asm.alu_imm32(AluOp::Add, Reg::R10, 8);
        self.asm.alu_imm32(AluOp::Subtract, Reg::Rcx, 1);
        self.asm.test(Reg::Rcx, Reg::Rcx);
        self.asm.jump_if(Cond::NotEqual, loop_label);
        if tail > 0 {
            self.zero_block(BlockTarget::Register(Reg::R10), tail)?;
        }
        Ok(())
    }

    pub(super) fn block_target(&self, address: MirVReg) -> Option<BlockTarget> {
        let desc = self.desc_of(address)?;
        if desc.index.is_some() {
            return None;
        }
        let DescBase::Slot(disp) = desc.base else {
            return None;
        };
        let total = i64::from(disp).checked_add(i64::from(desc.disp))?;
        let total = i32::try_from(total).ok()?;
        Some(BlockTarget::Memory(Mem::new(Reg::Rbp, total)))
    }
}

fn store_preserves_source(ty: &Ty) -> bool {
    !matches!(
        ty,
        Ty::F32 | Ty::Int(IntKind::BeU16 | IntKind::BeU32 | IntKind::BeU64)
    )
}
