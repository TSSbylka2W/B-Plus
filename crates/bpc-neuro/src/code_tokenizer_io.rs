use crate::code_tokenizer::{CODE_VOCAB_SIZE, CodeTokenizer};
use crate::{NeuroError, Result};
use std::fs;
use std::path::Path;

const MAGIC: &[u8; 8] = b"BPCCOD01";

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn take<'a>(bytes: &'a [u8], position: &mut usize, length: usize) -> Result<&'a [u8]> {
    let end = position
        .checked_add(length)
        .ok_or_else(|| NeuroError::Format("code vocab offset overflow".to_owned()))?;
    let slice = bytes
        .get(*position..end)
        .ok_or_else(|| NeuroError::Format("code vocab is truncated".to_owned()))?;
    *position = end;
    Ok(slice)
}

fn read_u32(bytes: &[u8], position: &mut usize) -> Result<u32> {
    let raw = take(bytes, position, 4)?;
    let array: [u8; 4] = raw
        .try_into()
        .map_err(|_| NeuroError::Format("code vocab integer is truncated".to_owned()))?;
    Ok(u32::from_le_bytes(array))
}

fn encode_tokenizer(tokenizer: &CodeTokenizer) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    push_u32(&mut out, crate::usize_to_u32(tokenizer.bytes.len()));
    for (index, value) in tokenizer.bytes.iter().enumerate() {
        push_u32(&mut out, crate::usize_to_u32(value.len()));
        out.extend_from_slice(value);
        let flag = u8::from(tokenizer.atomic.get(index).copied().unwrap_or(false));
        out.push(flag);
    }
    out
}

pub fn save_tokenizer(tokenizer: &CodeTokenizer, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, encode_tokenizer(tokenizer))?;
    Ok(())
}

pub fn load_tokenizer(path: &Path) -> Result<CodeTokenizer> {
    let bytes = fs::read(path)?;
    let mut position = 0_usize;
    let magic = take(&bytes, &mut position, MAGIC.len())?;
    if magic != MAGIC {
        return Err(NeuroError::Format(
            "code vocab file has an unknown magic".to_owned(),
        ));
    }
    let count = crate::u32_to_usize(read_u32(&bytes, &mut position)?);
    if count == 0 || count > CODE_VOCAB_SIZE {
        return Err(NeuroError::Format(
            "code vocab size is out of range".to_owned(),
        ));
    }
    let mut values = Vec::with_capacity(count);
    let mut flags = Vec::with_capacity(count);
    for _ in 0..count {
        let length = crate::u32_to_usize(read_u32(&bytes, &mut position)?);
        let value = take(&bytes, &mut position, length)?.to_vec();
        let flag = take(&bytes, &mut position, 1)?
            .first()
            .copied()
            .unwrap_or(0)
            != 0;
        values.push(value);
        flags.push(flag);
    }
    if position != bytes.len() {
        return Err(NeuroError::Format(
            "code vocab file has trailing bytes".to_owned(),
        ));
    }
    Ok(CodeTokenizer::from_parts(values, flags))
}

impl CodeTokenizer {
    pub fn save(&self, path: &Path) -> Result<()> {
        save_tokenizer(self, path)
    }

    pub fn load(path: &Path) -> Result<Self> {
        load_tokenizer(path)
    }
}
