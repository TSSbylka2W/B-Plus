use crate::opt_twist_hemisphere::{FLAT_LEN, OptHemisphere};
use std::path::{Path, PathBuf};

const MAGIC: [u8; 4] = *b"OPT2";

pub fn weights_path(root: &Path) -> PathBuf {
    root.join(".bpc").join("opt_hemisphere.bin")
}

fn decode(bytes: &[u8]) -> Option<Vec<f32>> {
    if bytes.get(..4) != Some(MAGIC.as_slice()) {
        return None;
    }
    let payload = bytes.get(4..)?;
    if payload.len() != FLAT_LEN * 4 {
        return None;
    }
    let (chunks, rest) = payload.as_chunks::<4>();
    if !rest.is_empty() {
        return None;
    }
    let mut values = Vec::with_capacity(FLAT_LEN);
    for raw in chunks {
        values.push(f32::from_le_bytes(*raw));
    }
    Some(values)
}

fn encode(hemisphere: &OptHemisphere) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + FLAT_LEN * 4);
    out.extend_from_slice(&MAGIC);
    for value in hemisphere.flatten() {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

pub fn load_or_seed(root: &Path) -> OptHemisphere {
    let mut hemisphere = OptHemisphere::seeded();
    if let Ok(bytes) = std::fs::read(weights_path(root))
        && let Some(data) = decode(&bytes)
    {
        let _ = hemisphere.restore(&data);
    }
    hemisphere
}

pub fn save(root: &Path, hemisphere: &OptHemisphere) {
    let path = weights_path(root);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, encode(hemisphere));
}
