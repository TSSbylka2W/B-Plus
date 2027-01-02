use super::{GpuTokenLogits, config_bytes};
use crate::gpu_snn_io::{bind_entry, read_buffer, storage_buffer, u32_bytes, uniform_buffer};
use crate::{NeuroError, Result, usize_to_u32};
use std::sync::mpsc;

pub type RowListSpans = (Vec<i32>, Vec<(usize, usize)>);

pub struct RowScratch {
    pub(super) rows: wgpu::Buffer,
    pub(super) config: wgpu::Buffer,
    pub(super) output: wgpu::Buffer,
    pub(super) staging: wgpu::Buffer,
    pub(super) bind: wgpu::BindGroup,
    pub(super) capacity: usize,
}

impl RowScratch {
    fn new(engine: &GpuTokenLogits, capacity: usize) -> Self {
        let device = &engine.context.device;
        let cap = u64::try_from(capacity).unwrap_or(1).max(1);
        let vocab = u64::try_from(engine.vocab).unwrap_or(0);
        let rows = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("logits-batch-rows"),
            size: cap.saturating_mul(4),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let config = uniform_buffer(device, "logits-batch-config", 16);
        let bytes = cap.saturating_mul(vocab).saturating_mul(4);
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("logits-batch-output"),
            size: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("logits-batch-staging"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("logits-batch-bind"),
            layout: &engine.batch_layout,
            entries: &[
                bind_entry(0, &config),
                bind_entry(1, &engine.weights),
                bind_entry(2, &rows),
                bind_entry(3, &output),
            ],
        });
        Self {
            rows,
            config,
            output,
            staging,
            bind,
            capacity,
        }
    }
}

fn write_row_bytes(rows: &[u32]) -> Vec<u8> {
    u32_bytes(rows)
}

impl GpuTokenLogits {
    pub fn token_rows_batch(&self, tokens: &[u32], start_position: usize) -> Result<Vec<Vec<i64>>> {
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

    pub fn rows_batch_flat(&self, rows: &[u32]) -> Result<Vec<i64>> {
        Ok(self
            .rows_batch_i32(rows)?
            .into_iter()
            .map(i64::from)
            .collect())
    }

    pub fn rows_batch_i32(&self, rows: &[u32]) -> Result<Vec<i32>> {
        let count = rows.len();
        if count == 0 {
            return Ok(Vec::new());
        }
        let mut guard = self
            .scratch
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let too_small = guard.as_ref().is_none_or(|item| item.capacity < count);
        if too_small {
            let capacity = count.next_power_of_two().max(512);
            *guard = Some(RowScratch::new(self, capacity));
        }
        let Some(scratch) = guard.as_mut() else {
            return Err(NeuroError::Model(
                "logits batch scratch unavailable".to_owned(),
            ));
        };
        let device = &self.context.device;
        let queue = &self.context.queue;
        queue.write_buffer(&scratch.rows, 0, &write_row_bytes(rows));
        queue.write_buffer(
            &scratch.config,
            0,
            &config_bytes(count, self.neurons, self.vocab, self.layers),
        );
        let total = count.saturating_mul(self.vocab);
        let size = u64::try_from(total).unwrap_or(0).saturating_mul(4);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("logits-batch-encoder"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("logits-batch-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.batch_pipeline);
            pass.set_bind_group(0, &scratch.bind, &[]);
            pass.dispatch_workgroups(
                usize_to_u32(self.vocab.div_ceil(64)).max(1),
                usize_to_u32(count).max(1),
                1,
            );
        }
        encoder.copy_buffer_to_buffer(&scratch.output, 0, &scratch.staging, 0, size);
        queue.submit(Some(encoder.finish()));
        let (sender, receiver) = mpsc::channel();
        scratch
            .staging
            .slice(..size)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| NeuroError::Model(format!("wgpu poll failed: {error}")))?;
        let mapped = receiver
            .recv()
            .map_err(|error| NeuroError::Model(format!("wgpu map channel failed: {error}")))?;
        mapped.map_err(|error| NeuroError::Model(format!("wgpu map failed: {error}")))?;
        let view = scratch
            .staging
            .slice(..size)
            .get_mapped_range()
            .map_err(|error| NeuroError::Model(format!("wgpu mapped range failed: {error}")))?;
        let values: Vec<i32> = view
            .as_chunks::<4>()
            .0
            .iter()
            .map(|chunk| i32::from_le_bytes(*chunk))
            .collect();
        drop(view);
        scratch.staging.unmap();
        drop(guard);
        Ok(values)
    }

    pub fn rows_batch(&self, rows: &[u32]) -> Result<Vec<Vec<i64>>> {
        let flat = self.rows_batch_flat(rows)?;
        if self.vocab == 0 {
            return Ok(Vec::new());
        }
        Ok(flat
            .chunks(self.vocab)
            .map(|chunk| chunk.to_vec())
            .collect())
    }

    pub fn rows_i32_for_lists(
        &self,
        start_position: usize,
        token_lists: &[Vec<u32>],
    ) -> Result<RowListSpans> {
        let neurons = usize_to_u32(self.neurons).max(1);
        let mut rows: Vec<u32> = Vec::new();
        let mut spans: Vec<(usize, usize)> = Vec::with_capacity(token_lists.len());
        for tokens in token_lists {
            let begin = rows.len();
            for (offset, &token) in tokens.iter().enumerate() {
                let position = start_position.saturating_add(offset);
                rows.push(
                    token
                        .wrapping_add(usize_to_u32(position))
                        .wrapping_rem(neurons),
                );
            }
            spans.push((begin, rows.len()));
        }
        Ok((self.rows_batch_i32(&rows)?, spans))
    }

    pub(super) fn rows_logits(&self, rows: &[u32]) -> Result<Vec<i64>> {
        let count = rows.len();
        if count == 0 {
            return Ok(vec![0_i64; self.vocab]);
        }
        let device = &self.context.device;
        let queue = &self.context.queue;
        let config = uniform_buffer(device, "logits-config", 16);
        let row_buffer = storage_buffer(device, "logits-context", &u32_bytes(rows));
        let output = storage_buffer(
            device,
            "logits-output",
            &u32_bytes(&vec![0_u32; self.vocab]),
        );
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
        let values = crate::gpu_snn_io::bytes_to_i32(&bytes);
        Ok(values.into_iter().map(i64::from).collect())
    }
}
