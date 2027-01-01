use super::{GpuTokenLogits, config_bytes};
use crate::gpu_snn_io::{
    bind_entry, bytes_to_i32, make_pipeline, read_buffer, storage_buffer, u32_bytes,
    uniform_buffer,
};
use crate::{Result, usize_to_u32};

const SCORE_SHADER: &str = include_str!("snn_candidate_score.wgsl");

pub(super) fn score_pipeline(
    device: &wgpu::Device,
) -> (wgpu::ComputePipeline, wgpu::BindGroupLayout) {
    make_pipeline(device, "snn_candidate_score", SCORE_SHADER)
}

impl GpuTokenLogits {
    pub fn candidate_scores(&self, candidates: &[Vec<u32>]) -> Result<Vec<i64>> {
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let count = candidates.len();
        let mut tokens: Vec<u32> = Vec::new();
        let mut offsets: Vec<u32> = Vec::with_capacity(count.saturating_add(1));
        offsets.push(0);
        for candidate in candidates {
            tokens.extend_from_slice(candidate);
            offsets.push(usize_to_u32(tokens.len()));
        }
        if tokens.is_empty() {
            return Ok(vec![0_i64; count]);
        }
        let device = &self.context.device;
        let queue = &self.context.queue;
        let config = uniform_buffer(device, "score-config", 16);
        let token_buffer = storage_buffer(device, "score-tokens", &u32_bytes(&tokens));
        let offset_buffer = storage_buffer(device, "score-offsets", &u32_bytes(&offsets));
        let output = storage_buffer(device, "score-output", &u32_bytes(&vec![0_u32; count]));
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("score-bind"),
            layout: &self.score_layout,
            entries: &[
                bind_entry(0, &config),
                bind_entry(1, &self.weights),
                bind_entry(2, &token_buffer),
                bind_entry(3, &offset_buffer),
                bind_entry(4, &output),
            ],
        });
        queue.write_buffer(
            &config,
            0,
            &config_bytes(count, self.neurons, self.vocab, self.layers),
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("score-encoder"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("score-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.score_pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(usize_to_u32(count).div_ceil(64).max(1), 1, 1);
        }
        queue.submit(Some(encoder.finish()));
        let size = u64::from(usize_to_u32(count)).saturating_mul(4);
        let bytes = read_buffer(device, queue, &output, size)?;
        let values = bytes_to_i32(&bytes);
        Ok(values.into_iter().map(i64::from).collect())
    }
}
