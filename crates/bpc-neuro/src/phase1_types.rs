use crate::brain_model::{BrainModel, BrainShape};
use crate::{NeuroError, Result};
use std::path::{Path, PathBuf};

pub const DEFAULT_NEURONS: usize = 4096;
pub const DEFAULT_CONTEXT_TOKENS: usize = 8;
pub const DEFAULT_TICKS: usize = 4;
pub const DEFAULT_MAX_DOCS: usize = 65_536;
pub const DEFAULT_MAX_SAMPLES: usize = 16_384;
pub const SAMPLE_DRIVE: i32 = 24;
pub const TARGET_SPIKES: u32 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Phase1Config {
    pub neurons: usize,
    pub context_tokens: usize,
    pub ticks: usize,
    pub max_docs: usize,
    pub max_samples: usize,
    pub eval_batch: usize,
}

impl Default for Phase1Config {
    fn default() -> Self {
        Self {
            neurons: DEFAULT_NEURONS,
            context_tokens: DEFAULT_CONTEXT_TOKENS,
            ticks: DEFAULT_TICKS,
            max_docs: DEFAULT_MAX_DOCS,
            max_samples: DEFAULT_MAX_SAMPLES,
            eval_batch: 128,
        }
    }
}

impl Phase1Config {
    pub fn validate(&self) -> Result<()> {
        if self.neurons == 0 || self.neurons > crate::gpu_snn_types::MAX_NEURONS {
            return Err(NeuroError::Model("phase1 neurons out of range".to_owned()));
        }
        if self.context_tokens == 0 || self.context_tokens > 32 {
            return Err(NeuroError::Model("phase1 context out of range".to_owned()));
        }
        if self.ticks == 0 || self.ticks > 16 {
            return Err(NeuroError::Model("phase1 ticks out of range".to_owned()));
        }
        if self.max_docs == 0 || self.max_samples == 0 {
            return Err(NeuroError::Model(
                "phase1 limits must be positive".to_owned(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Phase1Report {
    pub docs: usize,
    pub rust_docs: usize,
    pub bplus_docs: usize,
    pub rustup_docs: usize,
    pub generated_docs: usize,
    pub layers: usize,
    pub params: usize,
    pub tokens: usize,
    pub samples: usize,
    pub updates: usize,
    pub total_spikes: u32,
    pub active_ratio_ppm: u32,
    pub eligibility_peak: i32,
    pub backend: String,
    pub saved_weights: String,
    pub elapsed_ms: u128,
}

pub fn weights_path(root: &Path) -> PathBuf {
    crate::brain_model::resolve_brain_path(root)
}

pub fn shape_for_neurons(neurons: usize) -> Result<BrainShape> {
    if neurons == DEFAULT_NEURONS {
        BrainShape::big_default()
    } else {
        BrainShape::for_neurons(neurons)
    }
}

pub fn save_weights(root: &Path, neurons: usize, weights: &[i8]) -> Result<String> {
    let model = BrainModel::from_layer(neurons, weights.to_vec())?;
    model.save_for_root(root)
}

pub fn load_weights(root: &Path) -> Result<(usize, Vec<i8>)> {
    let model = BrainModel::load_for_root(root)?;
    let index = model.shape.layers.saturating_sub(1);
    let layer = model.layer(index).to_vec();
    Ok((model.shape.neurons, layer))
}
