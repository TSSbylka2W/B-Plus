use crate::brain_model::BrainModel;
use crate::{NeuroError, Result, u32_to_usize, usize_to_u32};
use std::fs;
use std::path::{Path, PathBuf};

pub const BRAIN_MAGIC: &[u8; 8] = b"BPCSNN02";
pub const LEGACY_MAGIC: &[u8; 8] = b"BPCSNN01";

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    bytes
        .get(offset..offset.saturating_add(4))
        .and_then(|value| <[u8; 4]>::try_from(value).ok())
        .map_or(0, u32::from_le_bytes)
}

pub fn weights_path(root: &Path) -> PathBuf {
    root.join(".bpc").join("neuro_gpu_snn.bin")
}

pub fn shared_brain_path() -> PathBuf {
    if let Ok(path) = std::env::var("BPC_SHARED_BRAIN")
        && !path.trim().is_empty()
    {
        return PathBuf::from(path);
    }
    PathBuf::from("C:/B-Plus/.bpc/neuro_gpu_snn.bin")
}

fn normalized(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase()
}

fn is_temp_root(root: &Path) -> bool {
    let root_text = normalized(root);
    let temp_text = normalized(&std::env::temp_dir());
    root_text.starts_with(&temp_text) || root_text.contains("/appdata/local/temp/")
}

pub fn resolve_brain_path(root: &Path) -> PathBuf {
    if is_temp_root(root) || (root.join("crates").is_dir() && root.join("std").is_dir()) {
        return weights_path(root);
    }
    shared_brain_path()
}

fn encode_weights(weights: &[i8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(weights.len());
    for weight in weights {
        bytes.push(u8::from_ne_bytes(weight.to_ne_bytes()));
    }
    bytes
}

fn decode_weights(payload: &[u8]) -> Vec<i8> {
    payload
        .iter()
        .map(|value| i8::from_ne_bytes((*value).to_ne_bytes()))
        .collect()
}

impl BrainModel {
    pub fn save_path(&self, path: &Path) -> Result<()> {
        if self.weights.len() != self.shape.params() {
            return Err(NeuroError::Format("brain weights length mismatch".to_owned()));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| NeuroError::Io(format!("cannot create brain dir: {error}")))?;
        }
        let mut bytes = Vec::with_capacity(20 + self.weights.len());
        bytes.extend_from_slice(BRAIN_MAGIC);
        bytes.extend_from_slice(&usize_to_u32(self.shape.layers).to_le_bytes());
        bytes.extend_from_slice(&usize_to_u32(self.shape.neurons).to_le_bytes());
        bytes.extend_from_slice(&usize_to_u32(self.weights.len()).to_le_bytes());
        bytes.extend_from_slice(&encode_weights(&self.weights));
        fs::write(path, &bytes)
            .map_err(|error| NeuroError::Io(format!("cannot write brain: {error}")))
    }

    pub fn load_path(path: &Path) -> Result<Self> {
        let bytes = fs::read(path)
            .map_err(|error| NeuroError::Io(format!("cannot read brain: {error}")))?;
        let magic = bytes.get(..8).unwrap_or(&[]);
        let (layers, neurons, count, offset) = if magic == BRAIN_MAGIC.as_slice() {
            (
                u32_to_usize(read_u32(&bytes, 8)),
                u32_to_usize(read_u32(&bytes, 12)),
                u32_to_usize(read_u32(&bytes, 16)),
                20_usize,
            )
        } else if magic == LEGACY_MAGIC.as_slice() {
            (
                1_usize,
                u32_to_usize(read_u32(&bytes, 8)),
                u32_to_usize(read_u32(&bytes, 12)),
                16_usize,
            )
        } else {
            return Err(NeuroError::Format("brain magic mismatch".to_owned()));
        };
        let shape = crate::brain_model::BrainShape::new(neurons, layers)?;
        if count != shape.params() {
            return Err(NeuroError::Format("brain payload size mismatch".to_owned()));
        }
        let payload = bytes.get(offset..).unwrap_or(&[]);
        if payload.len() != count {
            return Err(NeuroError::Format("brain payload is truncated".to_owned()));
        }
        Ok(Self {
            shape,
            weights: decode_weights(payload),
        })
    }

    pub fn load_for_root(root: &Path) -> Result<Self> {
        Self::load_path(&resolve_brain_path(root))
    }

    pub fn save_for_root(&self, root: &Path) -> Result<String> {
        let path = resolve_brain_path(root);
        self.save_path(&path)?;
        Ok(path.to_string_lossy().into_owned())
    }
}
