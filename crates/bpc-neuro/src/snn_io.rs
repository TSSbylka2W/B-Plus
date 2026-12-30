use crate::aligned_potentials::AlignedPotentials;
use crate::aligned_weights::AlignedWeights;
use crate::snn_core::{SnnCore, SnnLayer};
use crate::{NeuroError, Result, u32_to_usize, usize_to_u32};
use std::fs;
use std::path::Path;

const MAGIC: &[u8; 8] = b"BPCNSN71";
const FORMAT_VERSION: u32 = 2;
const MAX_LAYER_WIDTH: usize = 8192;
const MAX_LAYERS: usize = 16;
const MAX_SYNAPSES: usize = 20_000_000;

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn take<'a>(bytes: &'a [u8], position: &mut usize, length: usize) -> Result<&'a [u8]> {
    let end = position
        .checked_add(length)
        .ok_or_else(|| NeuroError::Format("snn offset overflow".to_owned()))?;
    let slice = bytes
        .get(*position..end)
        .ok_or_else(|| NeuroError::Format("snn file is truncated".to_owned()))?;
    *position = end;
    Ok(slice)
}

fn read_u32(bytes: &[u8], position: &mut usize) -> Result<u32> {
    let raw = take(bytes, position, 4)?;
    let array: [u8; 4] = raw
        .try_into()
        .map_err(|_| NeuroError::Format("snn integer is truncated".to_owned()))?;
    Ok(u32::from_le_bytes(array))
}

fn read_u64(bytes: &[u8], position: &mut usize) -> Result<u64> {
    let raw = take(bytes, position, 8)?;
    let array: [u8; 8] = raw
        .try_into()
        .map_err(|_| NeuroError::Format("snn integer is truncated".to_owned()))?;
    Ok(u64::from_le_bytes(array))
}

fn read_i16(bytes: &[u8], position: &mut usize) -> Result<i16> {
    let raw = take(bytes, position, 2)?;
    let array: [u8; 2] = raw
        .try_into()
        .map_err(|_| NeuroError::Format("snn integer is truncated".to_owned()))?;
    Ok(i16::from_le_bytes(array))
}

fn encode_layer(out: &mut Vec<u8>, layer: &SnnLayer) {
    push_u32(out, usize_to_u32(layer.inputs));
    push_u32(out, usize_to_u32(layer.outputs));
    push_u32(out, usize_to_u32(layer.inhibitory));
    out.extend_from_slice(&layer.threshold.to_le_bytes());
    for weight in layer.weights.iter() {
        out.extend_from_slice(&weight.to_le_bytes());
    }
    for potential in layer.potentials.iter() {
        out.extend_from_slice(&potential.to_le_bytes());
    }
}

fn encode_core(core: &SnnCore) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    push_u32(&mut out, FORMAT_VERSION);
    push_u64(&mut out, core.tick);
    push_u32(&mut out, usize_to_u32(core.layers.len()));
    for layer in &core.layers {
        encode_layer(&mut out, layer);
    }
    out
}

fn decode_layer(
    bytes: &[u8],
    position: &mut usize,
    total_synapses: &mut usize,
) -> Result<SnnLayer> {
    let inputs = u32_to_usize(read_u32(bytes, position)?);
    let outputs = u32_to_usize(read_u32(bytes, position)?);
    let inhibitory = u32_to_usize(read_u32(bytes, position)?);
    let threshold = read_i16(bytes, position)?;
    if inputs == 0 || outputs == 0 || inputs > MAX_LAYER_WIDTH || outputs > MAX_LAYER_WIDTH {
        return Err(NeuroError::Format("snn layer width is invalid".to_owned()));
    }
    let synapses = inputs
        .checked_mul(outputs)
        .ok_or_else(|| NeuroError::Format("snn layer overflow".to_owned()))?;
    let updated = total_synapses
        .checked_add(synapses)
        .ok_or_else(|| NeuroError::Format("snn synapse count overflow".to_owned()))?;
    if updated > MAX_SYNAPSES {
        return Err(NeuroError::Format("snn synapse budget exceeded".to_owned()));
    }
    *total_synapses = updated;
    let raw_weights = take(bytes, position, synapses)?;
    let weights: Vec<i8> = raw_weights
        .iter()
        .map(|byte| i8::from_le_bytes([*byte]))
        .collect();
    let potential_bytes = outputs
        .checked_mul(2)
        .ok_or_else(|| NeuroError::Format("snn potential size overflow".to_owned()))?;
    let raw_potentials = take(bytes, position, potential_bytes)?;
    let mut potentials = Vec::with_capacity(outputs);
    let (chunks, _) = raw_potentials.as_chunks::<2>();
    for chunk in chunks {
        potentials.push(i16::from_le_bytes(*chunk));
    }
    Ok(SnnLayer {
        inputs,
        outputs,
        weights: AlignedWeights::from_slice(inputs, outputs, &weights),
        potentials: AlignedPotentials::from_values(&potentials),
        threshold,
        inhibitory: inhibitory.min(outputs),
    })
}

impl SnnCore {
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, encode_core(self))?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self> {
        let bytes = fs::read(path)?;
        let magic_length = MAGIC.len();
        let magic = bytes
            .get(..magic_length)
            .ok_or_else(|| NeuroError::Format("snn file is truncated".to_owned()))?;
        if magic != MAGIC {
            return Err(NeuroError::Format(
                "snn file has an unknown magic".to_owned(),
            ));
        }
        let mut position = magic_length;
        let version = read_u32(&bytes, &mut position)?;
        if version != FORMAT_VERSION {
            return Err(NeuroError::Format(
                "unsupported snn format version".to_owned(),
            ));
        }
        let tick = read_u64(&bytes, &mut position)?;
        let layer_count = u32_to_usize(read_u32(&bytes, &mut position)?);
        if layer_count == 0 || layer_count > MAX_LAYERS {
            return Err(NeuroError::Format("snn layer count is invalid".to_owned()));
        }
        let mut layers = Vec::with_capacity(layer_count);
        let mut total_synapses = 0_usize;
        for _ in 0..layer_count {
            layers.push(decode_layer(&bytes, &mut position, &mut total_synapses)?);
        }
        if position != bytes.len() {
            return Err(NeuroError::Format("snn file has trailing bytes".to_owned()));
        }
        Ok(Self { layers, tick })
    }
}

#[cfg(test)]
mod tests {
    use super::SnnCore;

    #[test]
    fn snn_roundtrips_through_file() {
        let mut core = SnnCore::with_sizes(&[16, 32, 24]);
        core.layers[0].potentials[3] = -17;
        core.tick = 9;
        let path = std::env::temp_dir().join(format!("bpc-snn-{}.bin", std::process::id()));
        core.save(&path).expect("save snn");
        let loaded = SnnCore::load(&path).expect("load snn");
        assert_eq!(loaded.synapse_count(), core.synapse_count());
        assert_eq!(loaded.tick, 9);
        assert_eq!(loaded.layers.len(), core.layers.len());
        assert_eq!(loaded.layers[0].weights, core.layers[0].weights);
        assert_eq!(loaded.layers[0].potentials, core.layers[0].potentials);
        let _ = std::fs::remove_file(path);
    }
}
