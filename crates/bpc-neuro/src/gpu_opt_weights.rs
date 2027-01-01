use crate::gpu_opt_hemisphere::{GPU_FLAT_LEN, GpuOptHemisphere};
use std::path::{Path, PathBuf};

const MAGIC: [u8; 4] = *b"GPUH";

pub fn gpu_weights_path(root: &Path) -> PathBuf {
    root.join(".bpc").join("gpu_hemisphere.bin")
}

fn decode(bytes: &[u8]) -> Option<Vec<f32>> {
    if bytes.get(..4) != Some(MAGIC.as_slice()) {
        return None;
    }
    let payload = bytes.get(4..)?;
    if payload.len() != GPU_FLAT_LEN * 4 {
        return None;
    }
    let (chunks, rest) = payload.as_chunks::<4>();
    if !rest.is_empty() {
        return None;
    }
    let mut values = Vec::with_capacity(GPU_FLAT_LEN);
    for raw in chunks {
        values.push(f32::from_le_bytes(*raw));
    }
    Some(values)
}

fn encode(hemisphere: &GpuOptHemisphere) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + GPU_FLAT_LEN * 4);
    out.extend_from_slice(&MAGIC);
    for value in hemisphere.flatten() {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

pub fn load_or_seed(root: &Path) -> GpuOptHemisphere {
    let mut hemisphere = GpuOptHemisphere::seeded();
    if let Some(values) = std::fs::read(gpu_weights_path(root))
        .ok()
        .and_then(|bytes| decode(&bytes))
    {
        let _ = hemisphere.restore(&values);
    }
    hemisphere
}

pub fn save(root: &Path, hemisphere: &GpuOptHemisphere) {
    let path = gpu_weights_path(root);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, encode(hemisphere));
}
