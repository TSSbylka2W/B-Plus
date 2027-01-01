use super::{
    File, MAX_TENSORS, MAX_TOKEN_BYTES, MAX_VOCAB_BYTES, NeuroError, Result, Seek, SeekFrom,
    io_error, read_bytes, read_u32,
};
pub fn read_vocab(file: &mut File, offset: u64, len: u64) -> Result<Vec<String>> {
    if len > MAX_VOCAB_BYTES {
        return Err(NeuroError::Format("vocab blob too large".to_owned()));
    }
    file.seek(SeekFrom::Start(offset))
        .map_err(|error| io_error(&error))?;
    let count = usize::try_from(read_u32(file)?)
        .map_err(|_| NeuroError::Format("bad vocab count".to_owned()))?;
    if count > MAX_TENSORS {
        return Err(NeuroError::Format("vocab count out of range".to_owned()));
    }
    let mut tokens = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let bytes = read_bytes(file, MAX_TOKEN_BYTES)?;
        tokens
            .push(String::from_utf8(bytes).map_err(|error| NeuroError::Format(error.to_string()))?);
    }
    let end = file.stream_position().map_err(|error| io_error(&error))?;
    if end.saturating_sub(offset) != len {
        return Err(NeuroError::Format("vocab blob length mismatch".to_owned()));
    }
    Ok(tokens)
}
