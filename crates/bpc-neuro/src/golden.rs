use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::{NeuroError, Result};
use std::path::{Path, PathBuf};

pub const GOLDEN_FILE: &str = "neuro_gpu_snn.golden.bin";

pub fn golden_path(root: &Path) -> PathBuf {
    root.join(".bpc").join(GOLDEN_FILE)
}

pub fn save_golden(root: &Path, brain: &BrainModel) -> Result<PathBuf> {
    let path = golden_path(root);
    brain.save_path(&path)?;
    Ok(path)
}

pub fn load_golden(root: &Path) -> Result<BrainModel> {
    BrainModel::load_path(&golden_path(root))
}

pub fn degraded(baseline: i64, current: i64) -> bool {
    if baseline <= 0 {
        return false;
    }
    current.saturating_mul(100) <= baseline.saturating_mul(99)
}

pub fn rollback_if_degraded(
    root: &Path,
    brain: &mut BrainModel,
    baseline: i64,
    current: i64,
) -> Result<bool> {
    if !degraded(baseline, current) {
        return Ok(false);
    }
    let restored = load_golden(root)?;
    if restored.shape != brain.shape {
        return Err(NeuroError::Format(
            "golden checkpoint shape mismatch".to_owned(),
        ));
    }
    brain.weights = restored.weights;
    Ok(true)
}

pub fn control_metric(brain: &BrainModel, tokenizer: &CodeTokenizer, samples: &[&str]) -> i64 {
    let mut score = 0_i64;
    for sample in samples {
        let tokens: Vec<u32> = tokenizer.encode(sample).into_iter().take(64).collect();
        for (index, &token) in tokens.iter().enumerate() {
            let context = tokens.get(..index).unwrap_or(&[]);
            score = score.saturating_add(i64::from(brain.transition_score(context, token)));
        }
    }
    score
}
