use crate::gpu_snn_io::{
    GpuContext, bind_entry, bytes_to_u32, make_pipeline, read_buffer, storage_buffer, u32_bytes,
    uniform_buffer,
};
use crate::gpu_snn_types::AXES;
use crate::spiking_attention_cpu::run_cpu_reference;
use crate::{NeuroError, Result, u32_to_usize, usize_to_u32};

pub const KV_DIM: usize = 128;
pub const HASH_LANES: usize = 4;
pub const KV_DECAY: u32 = 2;
pub const KV_QUANTUM: u32 = 64;
pub const MAX_ATTN_STEPS: usize = 4096;
pub const MAX_ATTN_BATCH: usize = 512;
const ATTN_SHADER: &str = include_str!("snn_attention.wgsl");

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AttentionConfig {
    pub batch: usize,
    pub steps: usize,
    pub dim: usize,
    pub decay: u32,
}

impl AttentionConfig {
    pub fn new(batch: usize, steps: usize, dim: usize) -> Result<Self> {
        let config = Self {
            batch,
            steps,
            dim,
            decay: KV_DECAY,
        };
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        if self.batch == 0 || self.batch > MAX_ATTN_BATCH {
            return Err(NeuroError::Model("attention batch out of range".to_owned()));
        }
        if self.steps > MAX_ATTN_STEPS {
            return Err(NeuroError::Model("attention steps out of range".to_owned()));
        }
        if self.dim == 0 || self.dim > KV_DIM {
            return Err(NeuroError::Model("attention dim out of range".to_owned()));
        }
        if self.decay > 64 {
            return Err(NeuroError::Model("attention decay out of range".to_owned()));
        }
        Ok(())
    }

    pub fn kv_len(&self) -> usize {
        self.batch
            .saturating_mul(AXES)
            .saturating_mul(self.dim)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AttentionState {
    pub batch: usize,
    pub dim: usize,
    pub kv: Vec<u32>,
    pub norm: Vec<u32>,
}

pub fn hash_word(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb_352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846c_a68b);
    value ^ (value >> 16)
}

pub fn sat_add(left: u32, right: u32) -> u32 {
    left.saturating_add(right)
}

pub fn decay_value(value: u32, decay: u32) -> u32 {
    let high = (value >> 8).saturating_mul(decay);
    let low = ((value & 255).saturating_mul(decay)) >> 8;
    value.saturating_sub(high).saturating_sub(low)
}

pub fn pack_event(axis: usize, token: u32) -> u32 {
    let axis_word = usize_to_u32(axis % AXES) << 24;
    axis_word | (token & 0x00ff_ffff)
}

pub fn unpack_event(event: u32) -> (usize, u32) {
    (u32_to_usize((event >> 24) & 7), event & 0x00ff_ffff)
}

pub fn key_lane(token: u32, step: u32, axis: u32, lane: usize) -> u32 {
    let mixed = token
        ^ step.wrapping_mul(0x9e37_79b9)
        ^ axis.wrapping_mul(0x85eb_ca6b)
        ^ usize_to_u32(lane).wrapping_mul(0x9e37_79b1);
    hash_word(mixed)
}

pub fn key_hash(token: u32, step: u32, axis: u32) -> u32 {
    key_lane(token, step, axis, 0)
}

pub fn value_lane(token: u32, step: u32, axis: u32, lane: usize) -> u32 {
    let mixed = token
        ^ 0xa5a5_5a5a
        ^ step.wrapping_mul(0x27d4_eb2d)
        ^ axis.wrapping_mul(0x1656_67b1)
        ^ usize_to_u32(lane).wrapping_mul(0x85eb_ca77);
    hash_word(mixed)
}

pub fn value_hash(token: u32, step: u32, axis: u32) -> u32 {
    value_lane(token, step, axis, 0)
}

pub fn attention_readout(
    kv: &[u32],
    batch_index: usize,
    axis: usize,
    dim: usize,
    query_token: u32,
) -> u32 {
    let base = (batch_index * AXES + axis) * dim;
    let mut total = 0_u32;
    for channel in 0..dim {
        let lane = channel >> 5;
        let bit = channel & 31;
        let query = key_lane(query_token, 0, usize_to_u32(axis), lane);
        if (query >> bit) & 1 != 0 {
            let value = kv.get(base + channel).copied().unwrap_or(0);
            total = sat_add(total, value);
        }
    }
    total
}

impl AttentionState {
    pub fn zero(batch: usize, dim: usize) -> Self {
        let kv_len = batch.saturating_mul(AXES).saturating_mul(dim);
        Self {
            batch,
            dim,
            kv: vec![0_u32; kv_len],
            norm: vec![0_u32; batch.saturating_mul(AXES)],
        }
    }

    pub fn readout(&self, batch_index: usize, axis: usize, query_token: u32) -> u32 {
        attention_readout(&self.kv, batch_index, axis, self.dim, query_token)
    }

    pub fn absorb(&mut self, batch_index: usize, axis: usize, token: u32, step: u32) {
        let dim = self.dim;
        let base = (batch_index * AXES + axis) * dim;
        let norm_index = batch_index.saturating_mul(AXES).saturating_add(axis);
        let axis_u32 = usize_to_u32(axis);
        for channel in 0..dim {
            let lane = channel >> 5;
            let bit = channel & 31;
            let key = key_lane(token, step, axis_u32, lane);
            if (key >> bit) & 1 == 0 {
                continue;
            }
            let value = value_lane(token, step, axis_u32, lane);
            let existing = self.kv.get(base + channel).copied().unwrap_or(0);
            let decayed = decay_value(existing, KV_DECAY);
            let value_bit = (value >> bit) & 1;
            let increment = KV_QUANTUM.saturating_mul(value_bit.saturating_add(1));
            if let Some(slot) = self.kv.get_mut(base + channel) {
                *slot = sat_add(decayed, increment);
            }
            if let Some(slot) = self.norm.get_mut(norm_index) {
                *slot = sat_add(*slot, 1);
            }
        }
    }
}

pub struct SpikingAttention {
    context: GpuContext,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

fn pack_attention_config(config: &AttentionConfig) -> [u8; 32] {
    let mut out = [0_u8; 32];
    let values = [
        usize_to_u32(config.batch),
        usize_to_u32(config.steps),
        usize_to_u32(config.dim),
        config.decay,
        0,
        0,
        0,
        0,
    ];
    for (index, value) in values.iter().enumerate() {
        let start = index.saturating_mul(4);
        if let Some(slot) = out.get_mut(start..start.saturating_add(4)) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }
    out
}

impl SpikingAttention {
    pub fn new() -> Result<Self> {
        let context = GpuContext::new()?;
        let (pipeline, layout) =
            make_pipeline(&context.device, "snn_attention", ATTN_SHADER);
        Ok(Self {
            context,
            pipeline,
            layout,
        })
    }

    pub fn run(&self, config: &AttentionConfig, events: &[u32]) -> Result<AttentionState> {
        config.validate()?;
        let expected = config.batch.saturating_mul(config.steps);
        if events.len() != expected {
            return Err(NeuroError::Model("attention events length mismatch".to_owned()));
        }
        let device = &self.context.device;
        let queue = &self.context.queue;
        let kv_len = config.kv_len();
        let norm_len = config.batch.saturating_mul(AXES);
        let zero_kv = vec![0_u32; kv_len];
        let zero_norm = vec![0_u32; norm_len];
        let config_buf = uniform_buffer(device, "attn-config", 32);
        let events_buf = storage_buffer(device, "attn-events", &u32_bytes(events));
        let kv_buf = storage_buffer(device, "attn-kv", &u32_bytes(&zero_kv));
        let norm_buf = storage_buffer(device, "attn-norm", &u32_bytes(&zero_norm));
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("attn-bind"),
            layout: &self.layout,
            entries: &[
                bind_entry(0, &config_buf),
                bind_entry(1, &events_buf),
                bind_entry(2, &kv_buf),
                bind_entry(3, &norm_buf),
            ],
        });
        queue.write_buffer(&config_buf, 0, &pack_attention_config(config));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("attn-encoder"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("attn-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(usize_to_u32(config.batch).max(1), 1, 1);
        }
        queue.submit(Some(encoder.finish()));
        let kv_bytes = read_buffer(
            device,
            queue,
            &kv_buf,
            u64::try_from(kv_len.saturating_mul(4)).unwrap_or(0),
        )?;
        let norm_bytes = read_buffer(
            device,
            queue,
            &norm_buf,
            u64::try_from(norm_len.saturating_mul(4)).unwrap_or(0),
        )?;
        Ok(AttentionState {
            batch: config.batch,
            dim: config.dim,
            kv: bytes_to_u32(&kv_bytes),
            norm: bytes_to_u32(&norm_bytes),
        })
    }

    pub fn run_or_cpu(&self, config: &AttentionConfig, events: &[u32]) -> Result<AttentionState> {
        self.run(config, events)
            .or_else(|_| run_cpu_reference(config, events))
    }
}

#[cfg(test)]
#[path = "spiking_attention_tests.rs"]
mod tests;
