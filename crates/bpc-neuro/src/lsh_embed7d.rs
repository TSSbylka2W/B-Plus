use crate::spike7d::{AXES, BitPlane256, PLANE_BITS, PLANE_WORDS, SpikeState7D};
use crate::{NeuroError, Result};

pub const LSH_KIND: u32 = 0x7D00_0001;
pub const LSH_BITS: usize = AXES * PLANE_BITS;
const LSH_MAGIC: [u8; 4] = *b"LSH7";
const LSH_HEADER: usize = 12;
const STATE_BYTES: usize = AXES * PLANE_WORDS * 8;
const MAX_FOLD: usize = 8192;

fn mix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn sign_flip(seed: u64, index: usize) -> f32 {
    let index = u64::try_from(index).unwrap_or(0);
    if mix64(seed ^ index).is_multiple_of(2) {
        1.0
    } else {
        -1.0
    }
}

fn signed(seed: u64, index: usize, value: f32) -> f32 {
    value * sign_flip(seed, index)
}

fn fwht(values: &mut [f32]) {
    let size = values.len();
    let mut half = 1_usize;
    while half < size {
        let mut start = 0_usize;
        while start < size {
            let end = start.saturating_add(half).min(size);
            for index in start..end {
                let Some(other) = index.checked_add(half) else {
                    continue;
                };
                let Some(&first) = values.get(index) else {
                    continue;
                };
                let Some(&second) = values.get(other) else {
                    continue;
                };
                if let Some(slot) = values.get_mut(index) {
                    *slot = first + second;
                }
                if let Some(slot) = values.get_mut(other) {
                    *slot = first - second;
                }
            }
            start = start.saturating_add(half.saturating_mul(2));
        }
        half = half.saturating_mul(2);
    }
}

pub fn project_vector(values: &[f32], seed: u64) -> SpikeState7D {
    let mut state = SpikeState7D::empty();
    if values.is_empty() {
        return state;
    }
    let size = values
        .len()
        .next_power_of_two()
        .clamp(256, MAX_FOLD);
    let mut buffer = vec![0.0_f32; size];
    for (index, &value) in values.iter().enumerate() {
        if !value.is_finite() {
            continue;
        }
        let slot = index % size;
        if let Some(target) = buffer.get_mut(slot) {
            *target += signed(seed, index, value);
        }
    }
    for (index, slot) in buffer.iter_mut().enumerate() {
        *slot = signed(seed ^ 0xA5A5_5A5A, index, *slot);
    }
    fwht(&mut buffer);
    for bit_index in 0..LSH_BITS {
        let coordinate = bit_index.saturating_mul(13).saturating_add(7) % size;
        let Some(&value) = buffer.get(coordinate) else {
            continue;
        };
        if signed(seed ^ 0x3C3C_C3C3, bit_index, value) > 0.0 {
            state.insert(bit_index / PLANE_BITS, bit_index % PLANE_BITS);
        }
    }
    state
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32> {
    let end = offset
        .checked_add(4)
        .ok_or_else(|| NeuroError::Format("lsh offset overflow".to_owned()))?;
    let slice = bytes
        .get(offset..end)
        .ok_or_else(|| NeuroError::Format("lsh payload is truncated".to_owned()))?;
    let (chunk, _) = slice.as_chunks::<4>();
    Ok(u32::from_le_bytes(chunk[0]))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64> {
    let end = offset
        .checked_add(8)
        .ok_or_else(|| NeuroError::Format("lsh offset overflow".to_owned()))?;
    let slice = bytes
        .get(offset..end)
        .ok_or_else(|| NeuroError::Format("lsh payload is truncated".to_owned()))?;
    let (chunk, _) = slice.as_chunks::<8>();
    Ok(u64::from_le_bytes(chunk[0]))
}

fn decode_state(bytes: &[u8], offset: usize) -> Result<SpikeState7D> {
    let mut state = SpikeState7D::empty();
    for axis in 0..AXES {
        let mut words = [0_u64; PLANE_WORDS];
        for (slot, word) in words.iter_mut().enumerate() {
            let base = offset + (axis * PLANE_WORDS + slot) * 8;
            *word = read_u64(bytes, base)?;
        }
        if let Some(plane) = state.planes.get_mut(axis) {
            *plane = BitPlane256::from_words(words);
        }
    }
    Ok(state)
}

pub fn decode_lsh_payload(bytes: &[u8]) -> Result<(usize, Vec<SpikeState7D>)> {
    if bytes.get(..4) != Some(LSH_MAGIC.as_slice()) {
        return Err(NeuroError::Format("not an LSH7 payload".to_owned()));
    }
    let vocab = usize::try_from(read_u32(bytes, 4)?)
        .map_err(|_| NeuroError::Format("lsh vocab overflow".to_owned()))?;
    let cols = usize::try_from(read_u32(bytes, 8)?)
        .map_err(|_| NeuroError::Format("lsh cols overflow".to_owned()))?;
    let expected = vocab
        .checked_mul(STATE_BYTES)
        .and_then(|size| size.checked_add(LSH_HEADER))
        .ok_or_else(|| NeuroError::Format("lsh payload size overflow".to_owned()))?;
    if bytes.len() != expected {
        return Err(NeuroError::Format("lsh payload size mismatch".to_owned()));
    }
    let mut states = Vec::with_capacity(vocab);
    for index in 0..vocab {
        let offset = LSH_HEADER + index * STATE_BYTES;
        states.push(decode_state(bytes, offset)?);
    }
    Ok((cols, states))
}

fn encode_state(out: &mut Vec<u8>, state: &SpikeState7D) {
    for axis in 0..AXES {
        if let Some(plane) = state.planes.get(axis) {
            for word in plane.words() {
                out.extend_from_slice(&word.to_le_bytes());
            }
        }
    }
}

pub fn encode_lsh_payload(planes: &[SpikeState7D], cols: usize) -> Result<Vec<u8>> {
    let vocab = u32::try_from(planes.len())
        .map_err(|_| NeuroError::Format("lsh vocab overflow".to_owned()))?;
    let columns = u32::try_from(cols)
        .map_err(|_| NeuroError::Format("lsh cols overflow".to_owned()))?;
    let mut out = Vec::with_capacity(LSH_HEADER + planes.len().saturating_mul(STATE_BYTES));
    out.extend_from_slice(&LSH_MAGIC);
    out.extend_from_slice(&vocab.to_le_bytes());
    out.extend_from_slice(&columns.to_le_bytes());
    for state in planes {
        encode_state(&mut out, state);
    }
    Ok(out)
}

pub fn state_bits(state: &SpikeState7D) -> usize {
    state.planes.iter().map(BitPlane256::count).sum()
}
