use crate::gpu_snn_io::{
    GpuContext, bind_entry, bytes_to_i32, make_pipeline, read_buffer, storage_buffer, u32_bytes,
    uniform_buffer,
};
use crate::brain_model_slice::CONTEXT_TOKEN_LIMIT;
use crate::{NeuroError, Result, usize_to_u32};
use rayon::prelude::*;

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

    pub fn token_rows_batch(
        &self,
        tokens: &[u32],
        start_position: usize,
    ) -> Result<Vec<Vec<i64>>> {
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let neurons_u32 = usize_to_u32(self.neurons).max(1);
        let rows: Vec<u32> = tokens
            .iter()
            .enumerate()
            .map(|(offset, &token)| {
                let position = start_position.saturating_add(offset);
                token
                    .wrapping_add(usize_to_u32(position))
                    .wrapping_rem(neurons_u32)
            })
            .collect();
        self.rows_batch(&rows)
    }

    pub fn rows_batch(&self, rows: &[u32]) -> Result<Vec<Vec<i64>>> {
        let count = rows.len();
        if count == 0 {
            return Ok(Vec::new());
        }
        let device = &self.context.device;
        let queue = &self.context.queue;
        let config = uniform_buffer(device, "logits-batch-config", 16);
        let row_buffer = storage_buffer(device, "logits-batch-context", &u32_bytes(rows));
        let total = count.saturating_mul(self.vocab);
        let output_size = usize_to_u32(total);
        let output =
            storage_buffer(device, "logits-batch-output", &u32_bytes(&vec![0_u32; total]));
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("logits-batch-bind"),
            layout: &self.batch_layout,
            entries: &[
                bind_entry(0, &config),
                bind_entry(1, &self.weights),
                bind_entry(2, &row_buffer),
                bind_entry(3, &output),
            ],
        });
        queue.write_buffer(
            &config,
            0,
            &config_bytes(count, self.neurons, self.vocab, self.layers),
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("logits-batch-encoder"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("logits-batch-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.batch_pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(
                usize_to_u32(self.vocab.div_ceil(64)).max(1),
                usize_to_u32(count).max(1),
                1,
            );
        }
        queue.submit(Some(encoder.finish()));
        let size = u64::from(output_size).saturating_mul(4);
        let bytes = read_buffer(device, queue, &output, size)?;
        let values = bytes_to_i32(&bytes);
        Ok(values
            .chunks(self.vocab)
            .map(|chunk| chunk.iter().map(|&value| i64::from(value)).collect())
            .collect())
    }

    fn rows_logits(&self, rows: &[u32]) -> Result<Vec<i64>> {
        let count = rows.len();
        if count == 0 {
            return Ok(vec![0_i64; self.vocab]);
        }
        let device = &self.context.device;
        let queue = &self.context.queue;
        let config = uniform_buffer(device, "logits-config", 16);
        let row_buffer = storage_buffer(device, "logits-context", &u32_bytes(rows));
        let output =
            storage_buffer(device, "logits-output", &u32_bytes(&vec![0_u32; self.vocab]));
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("logits-bind"),
            layout: &self.layout,
            entries: &[
                bind_entry(0, &config),
                bind_entry(1, &self.weights),
                bind_entry(2, &row_buffer),
                bind_entry(3, &output),
            ],
        });
        queue.write_buffer(
            &config,
            0,
            &config_bytes(count, self.neurons, self.vocab, self.layers),
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("logits-encoder"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("logits-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(usize_to_u32(self.vocab.div_ceil(64)).max(1), 1, 1);
        }
        queue.submit(Some(encoder.finish()));
        let size = u64::try_from(self.vocab.saturating_mul(4)).unwrap_or(0);
        let bytes = read_buffer(device, queue, &output, size)?;
        let values = bytes_to_i32(&bytes);
        Ok(values.into_iter().map(i64::from).collect())
    }
}

#[path = "gpu_candidate_score.rs"]
mod candidate;

#[cfg(test)]
#[path = "gpu_token_logits_tests.rs"]
mod tests;
