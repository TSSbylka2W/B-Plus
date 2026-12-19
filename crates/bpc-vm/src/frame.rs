use crate::error::VmError;
use crate::memory::Memory;
use bpc_mir::MirFunction;

#[derive(Clone)]
pub struct Frame {
    pub base: u64,
    pub offsets: Vec<u64>,
}

pub fn allocate(memory: &mut Memory, function: &MirFunction) -> Result<Frame, VmError> {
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
    let bytes = usize::try_from(cursor).map_err(|_| VmError::new("stack frame too large"))?;
    let base = memory.alloc_bytes_aligned(bytes.max(1), 16);
    Ok(Frame { base, offsets })
}
