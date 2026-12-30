use super::BackendError;
pub fn align_up(offset: u32, align: u32) -> Result<u32, BackendError> {
    if align == 0 {
        return Ok(offset);
    }
    let mask = align - 1;
    offset
        .checked_add(mask)
        .map(|value| value & !mask)
        .ok_or_else(|| BackendError::new("push-constant offset overflow"))
}
