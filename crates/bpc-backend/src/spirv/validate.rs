use crate::error::BackendError;
use crate::spirv::opcodes::*;

pub(crate) fn validate_words(words: &[u32]) -> Result<(), BackendError> {
    let Some(&magic) = words.first() else {
        return Err(BackendError::new("SPIR-V module is empty"));
    };
    if magic != MAGIC {
        return Err(BackendError::new(format!(
            "invalid SPIR-V magic 0x{magic:08X}"
        )));
    }
    let Some(&version) = words.get(1) else {
        return Err(BackendError::new("SPIR-V header is truncated"));
    };
    if version != VERSION {
        return Err(BackendError::new(format!(
            "unsupported SPIR-V version 0x{version:08X} (expected 1.5)"
        )));
    }
    let Some(&bound) = words.get(3) else {
        return Err(BackendError::new("SPIR-V header is missing a bound"));
    };
    if bound == 0 {
        return Err(BackendError::new("SPIR-V bound must be non-zero"));
    }
    let Some(&schema) = words.get(4) else {
        return Err(BackendError::new("SPIR-V header is missing a schema"));
    };
    if schema != 0 {
        return Err(BackendError::new("SPIR-V schema must be zero"));
    }
    let mut index = 5usize;
    let mut instructions = 0usize;
    while index < words.len() {
        let Some(&word) = words.get(index) else {
            return Err(BackendError::new("SPIR-V instruction stream is truncated"));
        };
        let count = usize::try_from(word >> 16)
            .map_err(|_| BackendError::new("SPIR-V instruction word count overflow"))?;
        if count == 0 {
            return Err(BackendError::new("SPIR-V instruction has zero word count"));
        }
        let end = index
            .checked_add(count)
            .ok_or_else(|| BackendError::new("SPIR-V instruction extent overflow"))?;
        if end > words.len() {
            return Err(BackendError::new("SPIR-V instruction extends past the module end"));
        }
        instructions += 1;
        index = end;
    }
    if instructions == 0 {
        return Err(BackendError::new("SPIR-V module has no instructions"));
    }
    Ok(())
}

pub(crate) fn validate_bytes(bytes: &[u8]) -> Result<(), BackendError> {
    if bytes.len() < 20 || bytes.len() % 4 != 0 {
        return Err(BackendError::new(
            "SPIR-V byte stream must be at least 20 bytes and word aligned",
        ));
    }
    let mut words = Vec::with_capacity(bytes.len() / 4);
    for chunk in bytes.chunks_exact(4) {
        let mut raw = [0u8; 4];
        raw.copy_from_slice(chunk);
        words.push(u32::from_le_bytes(raw));
    }
    validate_words(&words)
}
