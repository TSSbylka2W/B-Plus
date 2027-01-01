use crate::gpu_snn_io::{GpuContext, make_pipeline, storage_buffer};
use crate::brain_model_slice::CONTEXT_TOKEN_LIMIT;
use crate::{NeuroError, Result, usize_to_u32};
use rayon::prelude::*;

#[path = "gpu_token_logits_rows.rs"]
mod rows;

const LOGITS_SHADER: &str = include_str!("snn_logits.wgsl");
const BATCH_SHADER: &str = include_str!("snn_logits_batch.wgsl");

pub struct GpuTokenLogits {
    context: GpuContext,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    batch_pipeline: wgpu::ComputePipeline,
    batch_layout: wgpu::BindGroupLayout,
    score_pipeline: wgpu::ComputePipeline,
    score_layout: wgpu::BindGroupLayout,
    weights: wgpu::Buffer,
    neurons: usize,
    vocab: usize,
    layers: usize,
    buffered_layers: usize,
    weight_bytes: u64,
    order: Vec<usize>,
    scratch: std::sync::Mutex<Option<rows::RowScratch>>,
}

fn config_bytes(count: usize, neurons: usize, vocab: usize, layers: usize) -> [u8; 16] {
    let mut out = [0_u8; 16];
    let values = [
        usize_to_u32(count),
        usize_to_u32(neurons),
        usize_to_u32(vocab),
        usize_to_u32(layers),
    ];
    for (index, value) in values.iter().enumerate() {
        let start = index.saturating_mul(4);
        if let Some(slot) = out.get_mut(start..start.saturating_add(4)) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }
    out
}

fn pack_weights(weights: &[i8], vocab: usize) -> Vec<u8> {
    if vocab > 0 && vocab % 4 == 0 {
        return weights
            .par_iter()
            .map(|weight| u8::from_ne_bytes(weight.to_ne_bytes()))
            .collect();
    }
    let row_words = vocab.div_ceil(4).max(1);
    let rows = weights.len().div_ceil(vocab.max(1));
    let mut packed = vec![0_u32; rows.saturating_mul(row_words)];
    for (index, &weight) in weights.iter().enumerate() {
        let row = index / vocab.max(1);
        let col = index % vocab.max(1);
        let word_index = row.saturating_mul(row_words).saturating_add(col / 4);
        let shift = (col % 4).saturating_mul(8);
        if let Some(slot) = packed.get_mut(word_index) {
            let value = u32::from(u8::from_ne_bytes(weight.to_ne_bytes()));
            *slot |= value << shift;
        }
    }
    let mut bytes = Vec::with_capacity(packed.len().saturating_mul(4));
    for word in packed {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes
}

impl GpuTokenLogits {
    pub fn new(neurons: usize, vocab: usize, weights: &[i8]) -> Result<Self> {
        Self::new_layered(neurons, vocab, &[weights])
    }

    pub fn new_layered(neurons: usize, vocab: usize, layers: &[&[i8]]) -> Result<Self> {
        Self::new_ordered(neurons, vocab, layers, &[])
    }

    pub fn new_ordered(
        neurons: usize,
        vocab: usize,
        active: &[&[i8]],
        rest: &[&[i8]],
    ) -> Result<Self> {
        let order: Vec<usize> = (0..active.len().saturating_add(rest.len())).collect();
        Self::build_ordered(neurons, vocab, active, rest, order)
    }

    pub fn new_ordered_indexed(
        neurons: usize,
        vocab: usize,
        active: &[&[i8]],
        rest: &[&[i8]],
        order: Vec<usize>,
    ) -> Result<Self> {
        Self::build_ordered(neurons, vocab, active, rest, order)
    }

    fn build_ordered(
        neurons: usize,
        vocab: usize,
        active: &[&[i8]],
        rest: &[&[i8]],
        order: Vec<usize>,
    ) -> Result<Self> {
        let expected = neurons.saturating_mul(vocab);
        if neurons == 0 || vocab == 0 || active.is_empty() {
            return Err(NeuroError::Model(
                "logits weight shape mismatch".to_owned(),
            ));
        }
        let layers: Vec<&[i8]> = active.iter().chain(rest.iter()).copied().collect();
        if order.len() != layers.len() {
            return Err(NeuroError::Model(
                "logits weight shape mismatch".to_owned(),
            ));
        }
        let mut bytes = Vec::new();
        for layer in &layers {
            if layer.len() != expected {
                return Err(NeuroError::Model(
                    "logits weight shape mismatch".to_owned(),
                ));
            }
            bytes.extend_from_slice(&pack_weights(layer, vocab));
        }
        let context = GpuContext::new()?;
        let (pipeline, layout) = make_pipeline(&context.device, "snn_logits", LOGITS_SHADER);
        let (batch_pipeline, batch_layout) =
            make_pipeline(&context.device, "snn_logits_batch", BATCH_SHADER);
        let (score_pipeline, score_layout) = candidate::score_pipeline(&context.device);
        let weight_bytes = u64::try_from(bytes.len()).unwrap_or(0);
        let weight_buffer = storage_buffer(&context.device, "logits-weights", &bytes);
        Ok(Self {
            context,
            pipeline,
            layout,
            batch_pipeline,
            batch_layout,
            score_pipeline,
            score_layout,
            weights: weight_buffer,
            neurons,
            vocab,
            layers: active.len(),
            buffered_layers: layers.len(),
            weight_bytes,
            order,
            scratch: std::sync::Mutex::new(None),
        })
    }

    pub fn patch_layer(&self, weights: &[i8], layer: usize) -> Result<bool> {
        let Some(position) = self.order.iter().position(|item| *item == layer) else {
            return Ok(false);
        };
        let expected = self.neurons.saturating_mul(self.vocab);
        if weights.len() != expected {
            return Err(NeuroError::Model(
                "logits weight shape mismatch".to_owned(),
            ));
        }
        let bytes = pack_weights(weights, self.vocab);
        let layer_bytes = u64::try_from(bytes.len()).unwrap_or(0);
        let offset = layer_bytes.saturating_mul(u64::try_from(position).unwrap_or(0));
        if offset.saturating_add(layer_bytes) > self.weight_bytes {
            return Err(NeuroError::Model(
                "logits weight shape mismatch".to_owned(),
            ));
        }
        self.context.queue.write_buffer(&self.weights, offset, &bytes);
        Ok(true)
    }

    pub fn patch_rows(&self, weights: &[i8], layer: usize, rows: &[usize]) -> Result<bool> {
        let Some(position) = self.order.iter().position(|item| *item == layer) else {
            return Ok(false);
        };
        let expected = self.neurons.saturating_mul(self.vocab);
        if weights.len() != expected || self.vocab == 0 {
            return Err(NeuroError::Model(
                "logits weight shape mismatch".to_owned(),
            ));
        }
        let row_bytes = usize_to_u32(self.vocab).div_ceil(4) as usize * 4;
        if self.vocab % 4 == 0 {
            let layer_offset = u64::try_from(row_bytes.saturating_mul(self.neurons)).unwrap_or(0)
                * u64::try_from(position).unwrap_or(0);
            for &row in rows {
                let start = row.saturating_mul(self.vocab);
                let Some(slice) = weights.get(start..start.saturating_add(self.vocab)) else {
                    continue;
                };
                let offset = layer_offset.saturating_add(
                    u64::try_from(row_bytes.saturating_mul(row)).unwrap_or(0),
                );
                if offset.saturating_add(u64::try_from(row_bytes).unwrap_or(0)) > self.weight_bytes {
                    continue;
                }
                let bytes: Vec<u8> = slice
                    .iter()
                    .map(|weight| u8::from_ne_bytes(weight.to_ne_bytes()))
                    .collect();
                self.context.queue.write_buffer(&self.weights, offset, &bytes);
            }
            return Ok(true);
        }
        let bytes = pack_weights(weights, self.vocab);
        let layer_bytes = u64::try_from(bytes.len()).unwrap_or(0);
        let offset = layer_bytes.saturating_mul(u64::try_from(position).unwrap_or(0));
        if offset.saturating_add(layer_bytes) > self.weight_bytes {
            return Err(NeuroError::Model(
                "logits weight shape mismatch".to_owned(),
            ));
        }
        self.context.queue.write_buffer(&self.weights, offset, &bytes);
        Ok(true)
    }

    pub fn rewrite_weights(&self, active: &[&[i8]], rest: &[&[i8]]) -> Result<()> {
        let expected = self.neurons.saturating_mul(self.vocab);
        let layers: Vec<&[i8]> = active.iter().chain(rest.iter()).copied().collect();
        if layers.len() != self.buffered_layers || active.len() != self.layers {
            return Err(NeuroError::Model(
                "logits weight shape mismatch".to_owned(),
            ));
        }
        let mut bytes = Vec::with_capacity(usize::try_from(self.weight_bytes).unwrap_or(0));
        for layer in &layers {
            if layer.len() != expected {
                return Err(NeuroError::Model(
                    "logits weight shape mismatch".to_owned(),
                ));
            }
            bytes.extend_from_slice(&pack_weights(layer, self.vocab));
        }
        if u64::try_from(bytes.len()).unwrap_or(0) != self.weight_bytes {
            return Err(NeuroError::Model(
                "logits weight shape mismatch".to_owned(),
            ));
        }
        self.context.queue.write_buffer(&self.weights, 0, &bytes);
        Ok(())
    }

    pub fn matches(&self, neurons: usize, vocab: usize, active: usize, total: usize) -> bool {
        self.neurons == neurons
            && self.vocab == vocab
            && self.layers == active
            && self.buffered_layers == total
    }

    pub fn weight_bytes(&self) -> u64 {
        self.weight_bytes
    }

    pub fn logits(&self, context_tokens: &[u32]) -> Result<Vec<i64>> {
        let start = context_tokens.len().saturating_sub(CONTEXT_TOKEN_LIMIT);
        let neurons_u32 = usize_to_u32(self.neurons);
        let mut rows = Vec::with_capacity(context_tokens.len().saturating_sub(start));
        for (offset, &token) in context_tokens.iter().enumerate().skip(start) {
            let index = token
                .wrapping_add(usize_to_u32(offset))
                .wrapping_rem(neurons_u32.max(1));
            rows.push(index);
        }
        self.rows_logits(&rows)
    }

    pub fn token_logits(&self, token: u32, position: usize) -> Result<Vec<i64>> {
        let neurons_u32 = usize_to_u32(self.neurons);
        let index = token
            .wrapping_add(usize_to_u32(position))
            .wrapping_rem(neurons_u32.max(1));
        self.rows_logits(&[index])
    }
}

#[path = "gpu_candidate_score.rs"]
mod candidate;

#[cfg(test)]
#[path = "gpu_token_logits_tests.rs"]
mod tests;
