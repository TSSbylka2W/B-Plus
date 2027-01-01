pub use crate::gpu_snn_cpu::run_cpu_reference;
use crate::gpu_snn_io::{
    GpuContext, bind_entry, bytes_to_i32, bytes_to_u32, i32_bytes, make_pipeline, read_buffer,
    storage_buffer, u32_bytes, uniform_buffer, weight_bytes,
};
use crate::gpu_snn_types::{
    GpuSnnConfig, GpuSnnOutput, INITIAL_THRESHOLD, POTENTIAL_OFFSET, SPIKE_OFFSET, STATE_STRIDE,
    SnnBackend, active_ratio_ppm, pack_config,
};
use crate::{NeuroError, Result, usize_to_u32};

const STEP_SHADER: &str = include_str!("snn_step.wgsl");
const HOMEOSTASIS_SHADER: &str = include_str!("snn_homeostasis.wgsl");

struct StepBuffers<'a> {
    config: &'a wgpu::Buffer,
    input: &'a wgpu::Buffer,
    output: &'a wgpu::Buffer,
    weights: &'a wgpu::Buffer,
    drive: &'a wgpu::Buffer,
    thresholds: &'a wgpu::Buffer,
    stats: &'a wgpu::Buffer,
}

struct HomeBuffers<'a> {
    config: &'a wgpu::Buffer,
    state: &'a wgpu::Buffer,
    thresholds: &'a wgpu::Buffer,
    stats: &'a wgpu::Buffer,
}

fn extract_spikes(state: &[u32], config: &GpuSnnConfig) -> Vec<u32> {
    let count = config.batch.saturating_mul(config.neurons);
    (0..count)
        .map(|idx| {
            state
                .get(idx * STATE_STRIDE + SPIKE_OFFSET)
                .copied()
                .unwrap_or(0)
        })
        .collect()
}

fn extract_potentials(state: &[u32], config: &GpuSnnConfig) -> Vec<i32> {
    let count = config.batch.saturating_mul(config.neurons);
    (0..count)
        .map(|idx| {
            let raw = state
                .get(idx * STATE_STRIDE + POTENTIAL_OFFSET)
                .copied()
                .unwrap_or(0);
            i32::from_ne_bytes(raw.to_ne_bytes())
        })
        .collect()
}

pub struct GpuSnn {
    context: GpuContext,
    step_pipeline: wgpu::ComputePipeline,
    step_layout: wgpu::BindGroupLayout,
    home_pipeline: wgpu::ComputePipeline,
    home_layout: wgpu::BindGroupLayout,
}

impl GpuSnn {
    pub fn new() -> Result<Self> {
        let context = GpuContext::new()?;
        let (step_pipeline, step_layout) = make_pipeline(&context.device, "snn_step", STEP_SHADER);
        let (home_pipeline, home_layout) =
            make_pipeline(&context.device, "snn_homeostasis", HOMEOSTASIS_SHADER);
        Ok(Self {
            context,
            step_pipeline,
            step_layout,
            home_pipeline,
            home_layout,
        })
    }

    pub fn backend_label(&self) -> &'static str {
        SnnBackend::GpuWgpu.label()
    }

    pub fn run(
        &self,
        config: &GpuSnnConfig,
        weights: &[i8],
        drive: &[i32],
    ) -> Result<GpuSnnOutput> {
        config.validate()?;
        let expected_weights = config
            .neurons
            .checked_mul(config.neurons)
            .ok_or_else(|| NeuroError::Model("gpu snn weight size overflow".to_owned()))?;
        if weights.len() != expected_weights {
            return Err(NeuroError::Model(
                "gpu snn weights length does not match neurons".to_owned(),
            ));
        }
        if drive.len() != config.spike_len()? {
            return Err(NeuroError::Model(
                "gpu snn drive length does not match batch".to_owned(),
            ));
        }
        self.dispatch(config, weights, drive)
    }

    pub fn run_or_cpu(
        &self,
        config: &GpuSnnConfig,
        weights: &[i8],
        drive: &[i32],
    ) -> Result<GpuSnnOutput> {
        self.run(config, weights, drive)
            .or_else(|_| run_cpu_reference(config, weights, drive))
    }

    fn dispatch(
        &self,
        config: &GpuSnnConfig,
        weights: &[i8],
        drive: &[i32],
    ) -> Result<GpuSnnOutput> {
        let device = &self.context.device;
        let queue = &self.context.queue;
        let state_size = config.state_len()?;
        let zero_state = vec![0_u32; state_size / 4];
        let state_a = storage_buffer(device, "snn-state-a", &u32_bytes(&zero_state));
        let state_b = storage_buffer(device, "snn-state-b", &u32_bytes(&zero_state));
        let weight_buf = storage_buffer(device, "snn-weights", &weight_bytes(weights));
        let drive_buf = storage_buffer(device, "snn-drive", &i32_bytes(drive));
        let thresholds = vec![INITIAL_THRESHOLD; config.neurons];
        let threshold_buf = storage_buffer(device, "snn-thresholds", &i32_bytes(&thresholds));
        let stats_zero = vec![0_u32; config.ticks.saturating_add(2)];
        let stats_buf = storage_buffer(device, "snn-stats", &u32_bytes(&stats_zero));
        let config_buf = uniform_buffer(device, "snn-config", 32);
        let step_a = self.step_bind(
            device,
            &StepBuffers {
                config: &config_buf,
                input: &state_a,
                output: &state_b,
                weights: &weight_buf,
                drive: &drive_buf,
                thresholds: &threshold_buf,
                stats: &stats_buf,
            },
        );
        let step_b = self.step_bind(
            device,
            &StepBuffers {
                config: &config_buf,
                input: &state_b,
                output: &state_a,
                weights: &weight_buf,
                drive: &drive_buf,
                thresholds: &threshold_buf,
                stats: &stats_buf,
            },
        );
        let home_a = self.home_bind(
            device,
            &HomeBuffers {
                config: &config_buf,
                state: &state_a,
                thresholds: &threshold_buf,
                stats: &stats_buf,
            },
        );
        let home_b = self.home_bind(
            device,
            &HomeBuffers {
                config: &config_buf,
                state: &state_b,
                thresholds: &threshold_buf,
                stats: &stats_buf,
            },
        );
        let groups = config.batch.saturating_mul(config.neurons);
        let workgroups = usize_to_u32(groups.div_ceil(64)).max(1);
        for tick in 0_usize..config.ticks {
            queue.write_buffer(&config_buf, 0, &pack_config(config, usize_to_u32(tick)));
            let (step_bind, home_bind) = if tick % 2 == 0 {
                (&step_a, &home_b)
            } else {
                (&step_b, &home_a)
            };
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("snn-tick"),
            });
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("snn-step-pass"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&self.step_pipeline);
                pass.set_bind_group(0, step_bind, &[]);
                pass.dispatch_workgroups(workgroups, 1, 1);
            }
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("snn-home-pass"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&self.home_pipeline);
                pass.set_bind_group(0, home_bind, &[]);
                pass.dispatch_workgroups(1, 1, 1);
            }
            queue.submit(Some(encoder.finish()));
        }
        collect_output(
            config,
            device,
            queue,
            &state_a,
            &state_b,
            &threshold_buf,
            &stats_buf,
        )
    }

    fn step_bind(&self, device: &wgpu::Device, buffers: &StepBuffers<'_>) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("snn-step-bind"),
            layout: &self.step_layout,
            entries: &[
                bind_entry(0, buffers.config),
                bind_entry(1, buffers.input),
                bind_entry(2, buffers.output),
                bind_entry(3, buffers.weights),
                bind_entry(4, buffers.drive),
                bind_entry(5, buffers.thresholds),
                bind_entry(6, buffers.stats),
            ],
        })
    }

    fn home_bind(&self, device: &wgpu::Device, buffers: &HomeBuffers<'_>) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("snn-home-bind"),
            layout: &self.home_layout,
            entries: &[
                bind_entry(0, buffers.config),
                bind_entry(1, buffers.state),
                bind_entry(2, buffers.thresholds),
                bind_entry(3, buffers.stats),
            ],
        })
    }
}

fn collect_output(
    config: &GpuSnnConfig,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    state_a: &wgpu::Buffer,
    state_b: &wgpu::Buffer,
    threshold_buf: &wgpu::Buffer,
    stats_buf: &wgpu::Buffer,
) -> Result<GpuSnnOutput> {
    let state_size = config.state_len()?;
    let groups = config.batch.saturating_mul(config.neurons);
    let final_state = if config.ticks.is_multiple_of(2) {
        state_a
    } else {
        state_b
    };
    let state_bytes = read_buffer(
        device,
        queue,
        final_state,
        u64::try_from(state_size).unwrap_or(0),
    )?;
    let threshold_size = u64::try_from(config.neurons.saturating_mul(4)).unwrap_or(0);
    let threshold_bytes = read_buffer(device, queue, threshold_buf, threshold_size)?;
    let metrics_size = u64::try_from(config.ticks.saturating_add(2).saturating_mul(4)).unwrap_or(0);
    let metrics_bytes = read_buffer(device, queue, stats_buf, metrics_size)?;
    let state = bytes_to_u32(&state_bytes);
    let final_thresholds = bytes_to_i32(&threshold_bytes);
    let tick_record = bytes_to_u32(&metrics_bytes);
    let tick_spikes: Vec<u32> = tick_record
        .iter()
        .skip(1)
        .take(config.ticks)
        .copied()
        .collect();
    let active_ratios_ppm = tick_spikes
        .iter()
        .map(|spikes| active_ratio_ppm(*spikes, groups))
        .collect();
    Ok(GpuSnnOutput {
        backend: SnnBackend::GpuWgpu,
        spikes: extract_spikes(&state, config),
        potentials: extract_potentials(&state, config),
        thresholds: final_thresholds,
        state,
        tick_spikes,
        active_ratios_ppm,
    })
}

#[cfg(test)]
#[path = "gpu_snn_tests.rs"]
mod tests;
