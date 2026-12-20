use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{Mem, Reg, Xmm};

#[derive(Clone, Copy)]
pub enum BlockTarget {
    Register(Reg),
    Memory(Mem),
}

#[derive(Clone, Copy)]
enum BlockWidth {
    Qword,
    Dword,
    Word,
    Byte,
}

impl Emitter<'_> {
    pub(super) fn copy_block(
        &mut self,
        dest: BlockTarget,
        source: BlockTarget,
        mut count: i32,
    ) -> Result<(), BackendError> {
        let mut offset = 0_i32;
        while count >= 32 && self.vec_avx {
            let source_mem = block_mem(source, offset)?;
            let dest_mem = block_mem(dest, offset)?;
            self.asm.avx_movdqu_load(Xmm::X0, source_mem);
            self.asm.avx_movdqu_store(dest_mem, Xmm::X0);
            offset = offset.saturating_add(32);
            count -= 32;
        }
        while count >= 16 {
            let source_mem = block_mem(source, offset)?;
            let dest_mem = block_mem(dest, offset)?;
            self.asm.movdqu_xmm_mem(Xmm::X0, source_mem);
            self.asm.movdqu_mem_xmm(dest_mem, Xmm::X0);
            offset = offset.saturating_add(16);
            count -= 16;
        }
        if count >= 8 {
            self.load_block(source, offset, BlockWidth::Qword)?;
            self.store_block(dest, offset, BlockWidth::Qword)?;
            offset = offset.saturating_add(8);
            count -= 8;
        }
        if count >= 4 {
            self.load_block(source, offset, BlockWidth::Dword)?;
            self.store_block(dest, offset, BlockWidth::Dword)?;
            offset = offset.saturating_add(4);
            count -= 4;
        }
        if count >= 2 {
            self.load_block(source, offset, BlockWidth::Word)?;
            self.store_block(dest, offset, BlockWidth::Word)?;
            offset = offset.saturating_add(2);
            count -= 2;
        }
        if count >= 1 {
            self.load_block(source, offset, BlockWidth::Byte)?;
            self.store_block(dest, offset, BlockWidth::Byte)?;
        }
        Ok(())
    }

    pub(super) fn zero_block(
        &mut self,
        base: BlockTarget,
        mut count: i32,
    ) -> Result<(), BackendError> {
        let mut offset = 0_i32;
        while count >= 8 {
            self.store_block(base, offset, BlockWidth::Qword)?;
            offset = offset.saturating_add(8);
            count -= 8;
        }
        if count >= 4 {
            self.store_block(base, offset, BlockWidth::Dword)?;
            offset = offset.saturating_add(4);
            count -= 4;
        }
        if count >= 2 {
            self.store_block(base, offset, BlockWidth::Word)?;
            offset = offset.saturating_add(2);
            count -= 2;
        }
        if count >= 1 {
            self.store_block(base, offset, BlockWidth::Byte)?;
        }
        Ok(())
    }

    fn load_block(
        &mut self,
        source: BlockTarget,
        offset: i32,
        width: BlockWidth,
    ) -> Result<(), BackendError> {
        match source {
            BlockTarget::Register(register) => self.load_register_block(register, offset, width),
            BlockTarget::Memory(mem) => {
                self.load_memory_block(add_offset(mem, offset)?, width);
            }
        }
        Ok(())
    }

    fn store_block(
        &mut self,
        dest: BlockTarget,
        offset: i32,
        width: BlockWidth,
    ) -> Result<(), BackendError> {
        match dest {
            BlockTarget::Register(register) => self.store_register_block(register, offset, width),
            BlockTarget::Memory(mem) => {
                self.store_memory_block(add_offset(mem, offset)?, width);
            }
        }
        Ok(())
    }

    fn load_register_block(&mut self, base: Reg, offset: i32, width: BlockWidth) {
        let mem = Mem::new(base, offset);
        match width {
            BlockWidth::Qword => self.asm.mov_reg_mem(Reg::Rax, mem),
            BlockWidth::Dword => self.asm.mov32_mem(Reg::Rax, mem),
            BlockWidth::Word => self.asm.movzx16_mem(Reg::Rax, mem),
            BlockWidth::Byte => self.asm.movzx8_mem(Reg::Rax, mem),
        }
    }

    fn load_memory_block(&mut self, mem: Mem, width: BlockWidth) {
        match width {
            BlockWidth::Qword => self.asm.mov_reg_mem(Reg::Rax, mem),
            BlockWidth::Dword => self.asm.mov32_mem(Reg::Rax, mem),
            BlockWidth::Word => self.asm.movzx16_mem(Reg::Rax, mem),
            BlockWidth::Byte => self.asm.movzx8_mem(Reg::Rax, mem),
        }
    }

    fn store_register_block(&mut self, base: Reg, offset: i32, width: BlockWidth) {
        let mem = Mem::new(base, offset);
        self.store_memory_block(mem, width);
    }

    fn store_memory_block(&mut self, mem: Mem, width: BlockWidth) {
        match width {
            BlockWidth::Qword => self.asm.mov_mem_reg(mem, Reg::Rax),
            BlockWidth::Dword => self.asm.mov_mem_reg32(mem, Reg::Rax),
            BlockWidth::Word => self.asm.mov_mem_reg16(mem, Reg::Rax),
            BlockWidth::Byte => self.asm.mov_mem_reg8(mem, Reg::Rax),
        }
    }
}

fn add_offset(mem: Mem, offset: i32) -> Result<Mem, BackendError> {
    let disp = mem
        .disp
        .checked_add(offset)
        .ok_or_else(|| BackendError::new("memory offset overflow"))?;
    Ok(Mem { disp, ..mem })
}

fn block_mem(target: BlockTarget, offset: i32) -> Result<Mem, BackendError> {
    match target {
        BlockTarget::Register(reg) => Ok(Mem::new(reg, offset)),
        BlockTarget::Memory(mem) => add_offset(mem, offset),
    }
}
