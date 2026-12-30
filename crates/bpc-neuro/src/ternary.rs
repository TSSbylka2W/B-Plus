use crate::{NeuroError, Result};

pub const TRITS_PER_BYTE: usize = 5;
const POW3: [u8; TRITS_PER_BYTE] = [1, 3, 9, 27, 81];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedTernary {
    pub bytes: Vec<u8>,
    pub len: usize,
}

fn trit_code(value: i8) -> Result<u8> {
    match value {
        -1 => Ok(0),
        0 => Ok(1),
        1 => Ok(2),
        _ => Err(NeuroError::Model(format!("invalid trit {value}"))),
    }
}

fn code_trit(code: u8) -> Result<i8> {
    match code {
        0 => Ok(-1),
        1 => Ok(0),
        2 => Ok(1),
        _ => Err(NeuroError::Format(format!("invalid trit code {code}"))),
    }
}

pub fn quantize_one(value: f32, threshold: f32) -> i8 {
    if !value.is_finite() {
        return 0;
    }
    let limit = threshold.abs();
    if value > limit {
        1
    } else if value < -limit {
        -1
    } else {
        0
    }
}

pub fn pack_trits(trits: &[i8]) -> Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(trits.len().div_ceil(TRITS_PER_BYTE));
    for chunk in trits.chunks(TRITS_PER_BYTE) {
        let mut byte = 0_u8;
        for (position, &trit) in chunk.iter().enumerate() {
            let code = trit_code(trit)?;
            byte += code * POW3[position];
        }
        bytes.push(byte);
    }
    Ok(bytes)
}

pub fn unpack_trits(bytes: &[u8], len: usize) -> Result<Vec<i8>> {
    let required = len.div_ceil(TRITS_PER_BYTE);
    if bytes.len() < required {
        return Err(NeuroError::Format(
            "packed ternary buffer is too short".to_owned(),
        ));
    }
    let mut out = Vec::with_capacity(len);
    for index in 0..len {
        let byte = bytes[index / TRITS_PER_BYTE];
        let code = (byte / POW3[index % TRITS_PER_BYTE]) % 3;
        out.push(code_trit(code)?);
    }
    Ok(out)
}

impl PackedTernary {
    pub fn from_trits(trits: &[i8]) -> Result<Self> {
        Ok(Self {
            bytes: pack_trits(trits)?,
            len: trits.len(),
        })
    }

    pub fn from_f32(values: &[f32], threshold: f32) -> Self {
        let trits: Vec<i8> = values
            .iter()
            .map(|value| quantize_one(*value, threshold))
            .collect();
        let bytes = pack_trits(&trits).unwrap_or_default();
        Self {
            bytes,
            len: trits.len(),
        }
    }

    pub fn decode(&self) -> Result<Vec<i8>> {
        unpack_trits(&self.bytes, self.len)
    }

    pub fn get(&self, index: usize) -> i8 {
        if index >= self.len {
            return 0;
        }
        let byte = self.bytes.get(index / TRITS_PER_BYTE).copied().unwrap_or(0);
        let code = (byte / POW3[index % TRITS_PER_BYTE]) % 3;
        code_trit(code).unwrap_or(0)
    }

    pub fn bits_per_weight_hundredths(&self) -> usize {
        if self.len == 0 {
            return 0;
        }
        self.bytes.len().saturating_mul(800) / self.len
    }
}
