use crate::error::VmError;
use crate::memory::Memory;
use bpc_mir::MirFunction;

#[derive(Clone)]
pub struct Frame {
    pub base: u64,
    pub offsets: Vec<u64>,
}

pub fn allocate(
    memory: &mut Memory,
    stack_top: &mut u64,
    function: &MirFunction,
) -> Result<Frame, VmError> {
    let base = *stack_top;
    let mut offsets = Vec::with_capacity(function.slots.len());
    let mut cursor = 0_u64;
    for slot in &function.slots {
        let align = u64::from(slot.align.max(1));
        let remainder = cursor % align;
        if remainder != 0 {
            cursor = cursor.saturating_add(align - remainder);
        }
        offsets.push(cursor);
        cursor = cursor.saturating_add(u64::from(slot.bytes.max(1)));
    }
    *stack_top = stack_top
        .checked_add(cursor)
        .ok_or_else(|| VmError::new("stack overflow"))?;
    memory.reserve(*stack_top);
    Ok(Frame { base, offsets })
}
