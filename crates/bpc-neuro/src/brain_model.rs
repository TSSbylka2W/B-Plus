pub use crate::brain_model_io::{
    BRAIN_MAGIC, LEGACY_MAGIC, resolve_brain_path, shared_brain_path, weights_path,
};
use crate::gpu_snn::GpuSnn;
use crate::gpu_snn_types::{GpuSnnConfig, GpuSnnOutput, MAX_NEURONS};
use crate::snn_trainer_types::{WEIGHT_MAX, WEIGHT_MIN, sparse_weight};
use crate::{NeuroError, Result, u32_to_usize};

pub const DEFAULT_BRAIN_NEURONS: usize = 4096;
pub const DEFAULT_BRAIN_LAYERS: usize = 64;
pub const MAX_BRAIN_LAYERS: usize = 64;
pub const BRAIN_DRIVE: i32 = 40;
pub const BRAIN_TICKS: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BrainShape {
    pub neurons: usize,
    pub layers: usize,
}

impl BrainShape {
    pub fn new(neurons: usize, layers: usize) -> Result<Self> {
        if neurons == 0 || neurons > MAX_NEURONS {
            return Err(NeuroError::Model("brain neurons out of range".to_owned()));
        }
        if layers == 0 || layers > MAX_BRAIN_LAYERS {
            return Err(NeuroError::Model("brain layers out of range".to_owned()));
        }
        Ok(Self { neurons, layers })
    }

    pub fn for_neurons(neurons: usize) -> Result<Self> {
        let layers = if neurons >= DEFAULT_BRAIN_NEURONS / 2 {
            DEFAULT_BRAIN_LAYERS
        } else if neurons >= 256 {
            2
        } else {
            1
        };
        Self::new(neurons, layers)
    }

    pub fn big_default() -> Result<Self> {
        Self::new(DEFAULT_BRAIN_NEURONS, DEFAULT_BRAIN_LAYERS)
    }

    pub fn layer_len(&self) -> usize {
        self.neurons.saturating_mul(self.neurons)
    }

    pub fn params(&self) -> usize {
        self.layer_len().saturating_mul(self.layers)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BrainModel {
    pub shape: BrainShape,
    pub weights: Vec<i8>,
}

impl BrainModel {
    pub fn new(shape: BrainShape) -> Result<Self> {
        let count = shape.params();
        let weights = (0..count)
            .map(|index| sparse_weight(index, shape.neurons))
            .collect();
        Ok(Self { shape, weights })
    }

    pub fn from_layer(neurons: usize, weights: Vec<i8>) -> Result<Self> {
        let shape = BrainShape::new(neurons, 1)?;
        if weights.len() != shape.params() {
            return Err(NeuroError::Model(
                "brain layer weights length mismatch".to_owned(),
            ));
        }
        Ok(Self { shape, weights })
    }

    pub fn layer(&self, index: usize) -> &[i8] {
        let len = self.shape.layer_len();
        let start = index.saturating_mul(len);
        let end = start.saturating_add(len).min(self.weights.len());
        self.weights.get(start..end).unwrap_or(&[])
    }

    pub fn layer_mut(&mut self, index: usize) -> &mut [i8] {
        let len = self.shape.layer_len();
        let start = index.saturating_mul(len);
        let end = start.saturating_add(len).min(self.weights.len());
        self.weights.get_mut(start..end).unwrap_or(&mut [])
    }

    pub fn associative_update(
        &mut self,
        context_tokens: &[u32],
        target: u32,
        learning_rate_milli: i32,
    ) -> usize {
        let n = self.shape.neurons;
        if n == 0 || context_tokens.is_empty() {
            return 0;
        }
        let delta = (learning_rate_milli / 100).clamp(1, 8);
        let post = u32_to_usize(target) % n;
        let mut updates = 0_usize;
        for layer in 0..self.shape.layers {
            let base = layer.saturating_mul(n).saturating_mul(n);
            for (position, &token) in context_tokens.iter().enumerate() {
                let pre = (u32_to_usize(token).wrapping_add(position)) % n;
                let index = base
                    .saturating_add(pre.saturating_mul(n))
                    .saturating_add(post);
                if let Some(slot) = self.weights.get_mut(index) {
                    let balanced = i32::from(*slot)
                        .saturating_add(delta)
                        .clamp(WEIGHT_MIN, WEIGHT_MAX);
                    let next = i8::try_from(balanced).unwrap_or(0);
                    if next != *slot {
                        *slot = next;
                        updates = updates.saturating_add(1);
                    }
                }
            }
        }
        updates
    }

    pub fn apply_context_reward(
        &mut self,
        context_tokens: &[u32],
        chosen_tokens: &[u32],
        reward_milli: i32,
    ) -> usize {
        let n = self.shape.neurons;
        if n == 0 || chosen_tokens.is_empty() {
            return 0;
        }
        let sign = reward_milli.signum();
        let magnitude = (reward_milli.abs() / 100).clamp(1, 8) * sign;
        let last = self.shape.layers.saturating_sub(1);
        let base = last.saturating_mul(n).saturating_mul(n);
        let mut updates = 0_usize;
        for (position, &token) in chosen_tokens.iter().enumerate() {
            let post = u32_to_usize(token) % n;
            let pre_token = context_tokens
                .get(context_tokens.len().saturating_sub(1).saturating_sub(position % 4))
                .copied()
                .unwrap_or_else(|| context_tokens.first().copied().unwrap_or(token));
            let pre = (u32_to_usize(pre_token).wrapping_add(position)) % n;
            let index = base
                .saturating_add(pre.saturating_mul(n))
                .saturating_add(post);
            if let Some(slot) = self.weights.get_mut(index) {
                let balanced = i32::from(*slot)
                    .saturating_add(magnitude)
                    .clamp(WEIGHT_MIN, WEIGHT_MAX);
                let next = i8::try_from(balanced).unwrap_or(0);
                if next != *slot {
                    *slot = next;
                    updates = updates.saturating_add(1);
                }
            }
        }
        updates
    }

    pub fn apply_token_rewards(
        &mut self,
        context_tokens: &[u32],
        chosen_tokens: &[u32],
        rewards_milli: &[i32],
    ) -> usize {
        let n = self.shape.neurons;
        if n == 0 || chosen_tokens.is_empty() {
            return 0;
        }
        let last = self.shape.layers.saturating_sub(1);
        let base = last.saturating_mul(n).saturating_mul(n);
        let mut updates = 0_usize;
        for (position, &token) in chosen_tokens.iter().enumerate() {
            let reward = rewards_milli.get(position).copied().unwrap_or(0);
            if reward == 0 {
                continue;
            }
            let magnitude = (reward.abs() / 100).clamp(1, 8);
            let delta = if reward > 0 { magnitude } else { -magnitude };
            let post = u32_to_usize(token) % n;
            let pre_token = context_tokens
                .get(context_tokens.len().saturating_sub(1).saturating_sub(position % 4))
                .copied()
                .unwrap_or_else(|| context_tokens.first().copied().unwrap_or(token));
            let pre = (u32_to_usize(pre_token).wrapping_add(position)) % n;
            let index = base
                .saturating_add(pre.saturating_mul(n))
                .saturating_add(post);
            if let Some(slot) = self.weights.get_mut(index) {
                let balanced = i32::from(*slot)
                    .saturating_add(delta)
                    .clamp(WEIGHT_MIN, WEIGHT_MAX);
                let next = i8::try_from(balanced).unwrap_or(0);
                if next != *slot {
                    *slot = next;
                    updates = updates.saturating_add(1);
                }
            }
        }
        updates
    }

    pub fn transition_score(&self, context_tokens: &[u32], token: u32) -> i32 {
        let n = self.shape.neurons;
        if n == 0 {
            return 0;
        }
        let last = self.shape.layers.saturating_sub(1);
        let base = last.saturating_mul(n).saturating_mul(n);
        let post = u32_to_usize(token) % n;
        let start = context_tokens.len().saturating_sub(8);
        let mut score = 0_i32;
        for (offset, &context) in context_tokens.iter().enumerate().skip(start) {
            let pre = (u32_to_usize(context).wrapping_add(offset)) % n;
            let index = base
                .saturating_add(pre.saturating_mul(n))
                .saturating_add(post);
            let weight = self.weights.get(index).copied().unwrap_or(0);
            score = score.saturating_add(i32::from(weight));
        }
        score
    }

    pub fn forward(
        &self,
        gpu: Option<&GpuSnn>,
        drive: &[i32],
        batch: usize,
        ticks: usize,
    ) -> Result<(String, GpuSnnOutput)> {
        let n = self.shape.neurons;
        let expected = batch.saturating_mul(n);
        if drive.len() != expected {
            return Err(NeuroError::Model("brain drive length mismatch".to_owned()));
        }
        let config = GpuSnnConfig::new(n, batch, ticks)?;
        let mut current = drive.to_vec();
        let mut backend = String::from("cpu-reference");
        let mut last_output = None;
        for layer in 0..self.shape.layers {
            let weights = self.layer(layer);
            let output = gpu.map_or_else(
                || crate::gpu_snn::run_cpu_reference(&config, weights, &current),
                |device| device.run_or_cpu(&config, weights, &current),
            )
            .map_err(|error| NeuroError::Model(format!("brain layer {layer}: {error}")))?;
            backend.clear();
            backend.push_str(output.backend.label());
            if layer + 1 < self.shape.layers {
                current = cascade_drive(&output, n, batch);
            }
            last_output = Some(output);
        }
        let output = last_output.ok_or_else(|| NeuroError::Model("brain has no layers".to_owned()))?;
        Ok((backend, output))
    }
}

pub fn cascade_drive(output: &GpuSnnOutput, neurons: usize, batch: usize) -> Vec<i32> {
    let mut next = vec![0_i32; batch.saturating_mul(neurons)];
    for batch_index in 0..batch {
        for neuron in 0..neurons {
            let index = batch_index.saturating_mul(neurons).saturating_add(neuron);
            let spike = output.spikes.get(index).copied().unwrap_or(0);
            let potential = output.potentials.get(index).copied().unwrap_or(0);
            if let Some(slot) = next.get_mut(index) {
                *slot = (potential / 8)
                    .saturating_add(i32::try_from(spike).unwrap_or(0).saturating_mul(BRAIN_DRIVE))
                    .clamp(-BRAIN_DRIVE, BRAIN_DRIVE.saturating_mul(2));
            }
        }
    }
    next
}

#[cfg(test)]
#[path = "brain_model_tests.rs"]
mod tests;
