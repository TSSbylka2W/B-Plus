use crate::error::BackendError;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const PAGE_SIZE: i32 = 4096;
const PROBE_OFFSET: i32 = -PAGE_SIZE;

pub fn negative(value: usize) -> Result<i32, BackendError> {
    i32::try_from(value)
        .ok()
        .and_then(i32::checked_neg)
        .ok_or_else(|| BackendError::new("frame offset overflow"))
}

fn disp(frame_base: i32, index: usize) -> Result<i32, BackendError> {
    i32::try_from(index + 1)
        .ok()
        .and_then(|count| count.checked_mul(8))
        .and_then(|bytes| frame_base.checked_add(bytes))
        .and_then(i32::checked_neg)
        .ok_or_else(|| BackendError::new("frame offset overflow"))
}

pub fn frame_sizes(frame_base: usize, saved_count: usize) -> Result<(i32, i32), BackendError> {
    let saved_size = saved_count
        .checked_mul(8)
        .ok_or_else(|| BackendError::new("frame is too large"))?;
    let total = frame_base
        .checked_add(saved_size)
        .ok_or_else(|| BackendError::new("frame is too large"))?;
    let frame_size = crate::regalloc::align_frame(total)
        .ok_or_else(|| BackendError::new("frame is too large"))?;
    let frame = i32::try_from(frame_size).map_err(|_| BackendError::new("frame is too large"))?;
    let base = i32::try_from(frame_base).map_err(|_| BackendError::new("frame is too large"))?;
    Ok((frame, base))
}

pub fn save(asm: &mut Assembler, frame_base: i32, saved: &[Reg]) -> Result<(), BackendError> {
    for (index, register) in saved.iter().enumerate() {
        asm.mov_mem_reg(Mem::new(Reg::Rbp, disp(frame_base, index)?), *register);
    }
    Ok(())
}

pub fn restore(asm: &mut Assembler, frame_base: i32, saved: &[Reg]) -> Result<(), BackendError> {
    for (index, register) in saved.iter().enumerate().rev() {
        asm.mov_reg_mem(*register, Mem::new(Reg::Rbp, disp(frame_base, index)?));
    }
    Ok(())
}

pub fn probe(asm: &mut Assembler, frame: i32) {
    if frame <= PAGE_SIZE {
        return;
    }
    let check = asm.label();
    let done = asm.label();
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, PROBE_OFFSET));
    asm.bind(check);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::Rax, 0));
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rsp);
    asm.jump_if(Cond::BelowEqual, done);
    asm.alu_imm32(AluOp::Subtract, Reg::Rax, PAGE_SIZE);
    asm.jump(check);
    asm.bind(done);
}
