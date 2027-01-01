use crate::brain_model::BrainModel;
use crate::{NeuroError, Result, u32_to_usize, usize_to_u32};
use std::fs;
use std::fs::File;
use std::io::{BufWriter, Read, Write};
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

const WRITE_CHUNK: usize = 1_048_576;

fn write_weights(out: &mut impl Write, weights: &[i8]) -> Result<()> {
    let mut buffer = Vec::with_capacity(WRITE_CHUNK);
    for chunk in weights.chunks(WRITE_CHUNK) {
        buffer.clear();
        buffer.extend(
            chunk
                .iter()
                .map(|value| u8::from_ne_bytes(value.to_ne_bytes())),
        );
        out.write_all(&buffer)
            .map_err(|error| NeuroError::Io(format!("cannot write brain payload: {error}")))?;
    }
    Ok(())
}

fn read_weights(file: &mut impl Read, count: usize) -> Result<Vec<i8>> {
    let mut weights = Vec::with_capacity(count);
    let mut buffer = vec![0_u8; WRITE_CHUNK.min(count.max(1))];
    let mut remaining = count;
    while remaining > 0 {
        let take = remaining.min(buffer.len());
        let target = buffer
            .get_mut(..take)
            .ok_or_else(|| NeuroError::Format("brain read buffer mismatch".to_owned()))?;
        file.read_exact(target)
            .map_err(|error| NeuroError::Io(format!("cannot read brain payload: {error}")))?;
        weights.extend(
            target
                .iter()
                .map(|value| i8::from_ne_bytes(value.to_ne_bytes())),
        );
        remaining = remaining.saturating_sub(take);
    }
    Ok(weights)
}

impl BrainModel {
    pub fn save_path(&self, path: &Path) -> Result<()> {
        if self.weights.len() != self.shape.params() {
            return Err(NeuroError::Format(
                "brain weights length mismatch".to_owned(),
            ));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| NeuroError::Io(format!("cannot create brain dir: {error}")))?;
        }
        let file = File::create(path)
            .map_err(|error| NeuroError::Io(format!("cannot create brain: {error}")))?;
        let mut out = BufWriter::new(file);
        out.write_all(BRAIN_MAGIC)
            .map_err(|error| NeuroError::Io(format!("cannot write brain magic: {error}")))?;
        out.write_all(&usize_to_u32(self.shape.layers).to_le_bytes())
            .map_err(|error| NeuroError::Io(format!("cannot write brain header: {error}")))?;
        out.write_all(&usize_to_u32(self.shape.neurons).to_le_bytes())
            .map_err(|error| NeuroError::Io(format!("cannot write brain header: {error}")))?;
        out.write_all(&usize_to_u32(self.weights.len()).to_le_bytes())
            .map_err(|error| NeuroError::Io(format!("cannot write brain header: {error}")))?;
        write_weights(&mut out, &self.weights)?;
        out.flush()
            .map_err(|error| NeuroError::Io(format!("cannot flush brain: {error}")))
    }

    pub fn load_path(path: &Path) -> Result<Self> {
        let mut file = File::open(path)
            .map_err(|error| NeuroError::Io(format!("cannot read brain: {error}")))?;
        let mut prefix = [0_u8; 20];
        file.read_exact(&mut prefix)
            .map_err(|error| NeuroError::Io(format!("cannot read brain header: {error}")))?;
        let magic = prefix.get(..8).unwrap_or(&[]);
        let (layers, neurons, count) = if magic == BRAIN_MAGIC.as_slice() {
            (
                u32_to_usize(read_u32(&prefix, 8)),
                u32_to_usize(read_u32(&prefix, 12)),
                u32_to_usize(read_u32(&prefix, 16)),
            )
        } else if magic == LEGACY_MAGIC.as_slice() {
            let legacy = [0_u8; 16];
            let Some(mut head) = legacy.get(..16).map(|_| [0_u8; 16]) else {
                return Err(NeuroError::Format("brain header too short".to_owned()));
            };
            let copy_len = prefix.len().min(12);
            if let (Some(dst), Some(src)) = (head.get_mut(..copy_len), prefix.get(4..4 + copy_len))
            {
                dst.copy_from_slice(src);
            }
            let mut tail = [0_u8; 4];
            file.read_exact(&mut tail)
                .map_err(|error| NeuroError::Io(format!("cannot read brain header: {error}")))?;
            if let Some(dst) = head.get_mut(12..16) {
                dst.copy_from_slice(&tail);
            }
            (
                1_usize,
                u32_to_usize(read_u32(&head, 0)),
                u32_to_usize(read_u32(&head, 4)),
            )
        } else {
            return Err(NeuroError::Format("brain magic mismatch".to_owned()));
        };
        let shape = crate::brain_model::BrainShape::new(neurons, layers)?;
        if count != shape.params() {
            return Err(NeuroError::Format("brain payload size mismatch".to_owned()));
        }
        Ok(Self {
            shape,
            weights: read_weights(&mut file, count)?,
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
