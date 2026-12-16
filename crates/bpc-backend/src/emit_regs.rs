use crate::error::BackendError;
use crate::x64::{Assembler, Mem, Reg};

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
