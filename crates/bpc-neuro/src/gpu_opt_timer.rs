use crate::gpu_opt_harness::kernel_source;
use crate::gpu_opt_hemisphere::GpuKnobs;
use crate::gpu_snn_io::{
    bind_entry, bytes_to_u32, make_pipeline, read_buffer, storage_buffer, u32_bytes,
};
use crate::{NeuroError, Result, usize_to_u32, usize_to_u64};

const TS_BYTES: u64 = 16;
const RESOLVE_BYTES: u64 = 256;

fn timestamp_device() -> Result<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        ..Default::default()
    }))
    .map_err(|error| NeuroError::Model(format!("wgpu adapter unavailable: {error}")))?;
    if !adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
        return Err(NeuroError::Model(
            "wgpu timestamp query unsupported by adapter".to_owned(),
        ));
    }
    let limits = adapter.limits();
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("bpc-gpu-opt-timer"),
        required_features: wgpu::Features::TIMESTAMP_QUERY,
        required_limits: limits,
        memory_hints: wgpu::MemoryHints::default(),
        trace: wgpu::Trace::Off,
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
    }))
    .map_err(|error| NeuroError::Model(format!("wgpu device unavailable: {error}")))
}

fn dispatch_groups(len: usize, knobs: &GpuKnobs) -> u32 {
    let ws = usize::try_from(knobs.workgroup_size.max(1)).unwrap_or(1);
    let unroll = usize::try_from(knobs.gpu_unroll.max(1)).unwrap_or(1);
    let per = ws.saturating_mul(unroll).max(1);
    usize_to_u32(len.div_ceil(per)).clamp(1, 65_535)
}

fn read_u64(bytes: &[u8], offset: usize) -> u64 {
    let Some(chunk) = bytes.get(offset..).and_then(|rest| rest.get(..8)) else {
        return 0;
    };
    let Ok(raw) = <[u8; 8]>::try_from(chunk) else {
        return 0;
    };
    u64::from_le_bytes(raw)
}

fn f64_from_u64(value: u64) -> f64 {
    let high = u32::try_from(value >> 32).unwrap_or(0);
    let low = u32::try_from(value & 0xffff_ffff).unwrap_or(0);
    f64::from(high).mul_add(4_294_967_296.0, f64::from(low))
}

pub fn run_kernel(input: &[u32], knobs: &GpuKnobs) -> Result<(Vec<u32>, f64)> {
    if input.is_empty() {
        return Err(NeuroError::Model("gpu opt harness needs non-empty input".to_owned()));
    }
    let (device, queue) = timestamp_device()?;
    let source = kernel_source(knobs);
    let (pipeline, layout) = make_pipeline(&device, "main", &source);
    let input_buffer = storage_buffer(&device, "gpu-opt-in", &u32_bytes(input));
    let output_size = usize_to_u64(input.len().saturating_mul(4));
    let output_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu-opt-out"),
        size: output_size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("gpu-opt-bind"),
        layout: &layout,
        entries: &[
            bind_entry(0, &input_buffer),
            bind_entry(1, &output_buffer),
        ],
    });
    let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("gpu-opt-timestamps"),
        ty: wgpu::QueryType::Timestamp,
        count: 2,
    });
    let resolve_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu-opt-resolve"),
        size: RESOLVE_BYTES,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let groups = dispatch_groups(input.len(), knobs);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("gpu-opt-encoder"),
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("gpu-opt-pass"),
            timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                query_set: &query_set,
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: Some(1),
            }),
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.dispatch_workgroups(groups, 1, 1);
    }
    encoder.resolve_query_set(&query_set, 0..2, &resolve_buffer, 0);
    queue.submit(Some(encoder.finish()));
    let ts_bytes = read_buffer(&device, &queue, &resolve_buffer, TS_BYTES)?;
    let out_bytes = read_buffer(&device, &queue, &output_buffer, output_size)?;
    let start = read_u64(&ts_bytes, 0);
    let end = read_u64(&ts_bytes, 8);
    let period_ns = f64::from(queue.get_timestamp_period());
    let elapsed_ms = f64_from_u64(end.saturating_sub(start)) * period_ns / 1_000_000.0;
    Ok((bytes_to_u32(&out_bytes), elapsed_ms))
}
