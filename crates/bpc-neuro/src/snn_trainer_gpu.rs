use crate::gpu_snn_io::{
    GpuContext, bind_entry, bytes_to_i32, i32_bytes, make_pipeline, read_buffer, storage_buffer,
    uniform_buffer,
};
use crate::snn_trainer::{StdpRewardConfig, WEIGHT_MAX, WEIGHT_MIN};
use crate::{NeuroError, Result, usize_to_u32};

const STDP_SHADER: &str = include_str!("stdp_reward.wgsl");

pub struct GpuStdp {
    context: GpuContext,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

impl GpuStdp {
    pub fn new() -> Result<Self> {
        let context = GpuContext::new()?;
        let (pipeline, layout) = make_pipeline(&context.device, "stdp_reward", STDP_SHADER);
        Ok(Self {
            context,
            pipeline,
            layout,
        })
    }

    pub fn apply(
        &self,
        weights: &mut [i8],
        eligibility: &mut [i32],
        config: &StdpRewardConfig,
    ) -> Result<usize> {
        if weights.len() != eligibility.len()
            || usize_to_u32(weights.len()) != config.count
        {
            return Err(NeuroError::Model(
                "stdp reward buffers do not match config".to_owned(),
            ));
        }
        if weights.is_empty() {
            return Ok(0);
        }
        let device = &self.context.device;
        let queue = &self.context.queue;
        let weight_init: Vec<i32> = weights.iter().map(|value| i32::from(*value)).collect();
        let weight_buf = storage_buffer(device, "stdp-weights", &i32_bytes(&weight_init));
        let eligibility_buf =
            storage_buffer(device, "stdp-eligibility", &i32_bytes(eligibility));
        let config_buf = uniform_buffer(device, "stdp-config", 32);
        queue.write_buffer(&config_buf, 0, &config.pack());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stdp-bind"),
            layout: &self.layout,
            entries: &[
                bind_entry(0, &config_buf),
                bind_entry(1, &weight_buf),
                bind_entry(2, &eligibility_buf),
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("stdp-encoder"),
        });
        let workgroups = usize_to_u32(weights.len().div_ceil(64)).max(1);
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("stdp-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(workgroups, 1, 1);
        }
        queue.submit(Some(encoder.finish()));
        let byte_len = u64::try_from(weights.len().saturating_mul(4)).unwrap_or(0);
        let weight_bytes = read_buffer(device, queue, &weight_buf, byte_len)?;
        let eligibility_bytes = read_buffer(device, queue, &eligibility_buf, byte_len)?;
        let new_weights = bytes_to_i32(&weight_bytes);
        let new_eligibility = bytes_to_i32(&eligibility_bytes);
        let mut updates = 0_usize;
        for (index, weight) in weights.iter_mut().enumerate() {
            let raw = new_weights
                .get(index)
                .copied()
                .unwrap_or_else(|| i32::from(*weight));
            let next_weight = i8::try_from(raw.clamp(WEIGHT_MIN, WEIGHT_MAX)).unwrap_or(0);
            if next_weight != *weight {
                *weight = next_weight;
                updates = updates.saturating_add(1);
            }
            if let Some(slot) = eligibility.get_mut(index) {
                *slot = new_eligibility.get(index).copied().unwrap_or(*slot);
            }
        }
        Ok(updates)
    }
}
