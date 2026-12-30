use crate::tokenizer::{Tokenizer, VOCAB_SIZE};
use crate::{NeuroError, Result, u32_to_usize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const MAGIC: &[u8; 8] = b"BPCNVOC1";

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn take<'a>(bytes: &'a [u8], position: &mut usize, length: usize) -> Result<&'a [u8]> {
    let end = position
        .checked_add(length)
        .ok_or_else(|| NeuroError::Format("vocab offset overflow".to_owned()))?;
    let slice = bytes
        .get(*position..end)
        .ok_or_else(|| NeuroError::Format("vocab file is truncated".to_owned()))?;
    *position = end;
    Ok(slice)
}

fn read_u32(bytes: &[u8], position: &mut usize) -> Result<u32> {
    let raw = take(bytes, position, 4)?;
    let array: [u8; 4] = raw
        .try_into()
        .map_err(|_| NeuroError::Format("vocab integer is truncated".to_owned()))?;
    Ok(u32::from_le_bytes(array))
}

impl Tokenizer {
    fn encode_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        push_u32(&mut out, crate::usize_to_u32(self.seed_count));
        push_u32(&mut out, crate::usize_to_u32(self.tokens.len()));
        push_u32(&mut out, crate::usize_to_u32(self.merges.len()));
        for piece in &self.tokens {
            push_u32(&mut out, crate::usize_to_u32(piece.len()));
            out.extend_from_slice(piece.as_bytes());
        }
        for (left, right, result) in &self.merges {
            push_u32(&mut out, *left);
            push_u32(&mut out, *right);
            push_u32(&mut out, *result);
        }
        out
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, self.encode_bytes())?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self> {
        let bytes = fs::read(path)?;
        let mut position = 0_usize;
        let magic = take(&bytes, &mut position, MAGIC.len())?;
        if magic != MAGIC {
            return Err(NeuroError::Format(
                "vocab file has an unknown magic".to_owned(),
            ));
        }
        let seed_count = u32_to_usize(read_u32(&bytes, &mut position)?);
        let token_count = u32_to_usize(read_u32(&bytes, &mut position)?);
        let merge_count = u32_to_usize(read_u32(&bytes, &mut position)?);
        if token_count > VOCAB_SIZE || token_count == 0 || seed_count > token_count {
            return Err(NeuroError::Format(
                "vocab dimensions are out of range".to_owned(),
            ));
        }
        let mut tokens = Vec::with_capacity(token_count);
        let mut token_ids = BTreeMap::new();
        for index in 0..token_count {
            let length = u32_to_usize(read_u32(&bytes, &mut position)?);
            let raw = take(&bytes, &mut position, length)?;
            let piece = String::from_utf8(raw.to_vec())
                .map_err(|_| NeuroError::Format("vocab token is not utf-8".to_owned()))?;
            token_ids
                .entry(piece.clone())
                .or_insert_with(|| crate::usize_to_u32(index));
            tokens.push(piece);
        }
        let mut merges = Vec::with_capacity(merge_count);
        let mut merge_ranks = BTreeMap::new();
        for rank in 0..merge_count {
            let left = read_u32(&bytes, &mut position)?;
            let right = read_u32(&bytes, &mut position)?;
            let result = read_u32(&bytes, &mut position)?;
            merges.push((left, right, result));
            merge_ranks.insert((left, right), (rank, result));
        }
        let mut tokenizer = Self {
            tokens,
            token_ids,
            merge_ranks,
            merges,
            seed_count,
            seeded_multi: Vec::new(),
        };
        tokenizer.seeded_multi = tokenizer.build_seeded_multi();
        Ok(tokenizer)
    }
}
