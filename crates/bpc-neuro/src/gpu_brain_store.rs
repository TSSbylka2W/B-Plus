use crate::brain_model::BrainModel;
use crate::gpu_brain::{BrainOp, BrainTrainReport, GPU_LAYERS};
use crate::gpu_snn_io::{
    GpuContext, bind_entry, bytes_to_u32, i32_bytes, make_pipeline, read_buffer, storage_buffer,
    u32_bytes, uniform_buffer, weight_bytes,
};
use crate::snn_trainer_types::{WEIGHT_MAX, WEIGHT_MIN};
use crate::{NeuroError, Result, usize_to_u32};
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

const TRAIN_SHADER: &str = include_str!("brain_train.wgsl");

struct ResidentLayer {
    buffer: wgpu::Buffer,
    checksum: u64,
}

struct BrainGpu {
    context: GpuContext,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    dummy: wgpu::Buffer,
    shape: Option<(usize, usize)>,
    layers: Vec<Option<ResidentLayer>>,
}

fn engine_slot() -> &'static Mutex<Option<BrainGpu>> {
    static ENGINE: OnceLock<Mutex<Option<BrainGpu>>> = OnceLock::new();
    ENGINE.get_or_init(|| Mutex::new(None))
}

fn layer_checksum(weights: &[i8]) -> u64 {
    let chunks = weights.as_chunks::<8>();
    let mut sum = 0_u64;
    for chunk in chunks.0 {
        let bytes = chunk.map(|weight| u8::from_ne_bytes(weight.to_ne_bytes()));
        sum = sum.wrapping_add(u64::from_le_bytes(bytes));
    }
    for (position, &weight) in chunks.1.iter().enumerate() {
        let byte = u64::from(u8::from_ne_bytes(weight.to_ne_bytes()));
        sum = sum.wrapping_add(byte.wrapping_shl(u32::try_from(position * 8).unwrap_or(0)));
    }
    let tag = u64::try_from(weights.len())
        .unwrap_or(0)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15);
    sum.wrapping_add(tag)
}

fn config_bytes(neurons: usize, op_count: usize) -> [u8; 16] {
    let mut out = [0_u8; 16];
    let values = [usize_to_u32(neurons), usize_to_u32(op_count), 0_u32, 0_u32];
    for (index, value) in values.iter().enumerate() {
        let start = index.saturating_mul(4);
        if let Some(slot) = out.get_mut(start..start.saturating_add(4)) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }
    out
}

fn active_layers(model: &BrainModel, ops: &[BrainOp]) -> Result<Vec<usize>> {
    let cells = model.shape.layer_len();
    let mut flags = vec![false; model.shape.layers];
    for op in ops {
        if op.delta == 0 {
            continue;
        }
        if op.layer >= model.shape.layers || op.index >= cells {
            return Err(NeuroError::Model("brain op out of range".to_owned()));
        }
        if let Some(flag) = flags.get_mut(op.layer) {
            *flag = true;
        }
    }
    let mut layers = Vec::new();
    for (layer, active) in flags.into_iter().enumerate() {
        if active {
            layers.push(layer);
        }
    }
    Ok(layers)
}

fn pack_batch_ops(ops: &[BrainOp], batch: &[usize]) -> Vec<u32> {
    let mut packed = Vec::with_capacity(ops.len().saturating_mul(2));
    for op in ops {
        if op.delta == 0 {
            continue;
        }
        let Some(slot) = batch.iter().position(|layer| *layer == op.layer) else {
            continue;
        };
        if slot >= GPU_LAYERS {
            continue;
        }
        let index = usize_to_u32(op.index) & 0x00ff_ffff;
        let layer = usize_to_u32(slot) << 24;
        packed.push(index | layer);
        packed.push(u32::from_ne_bytes(op.delta.to_ne_bytes()));
    }
    packed
}

fn apply_sparse(
    model: &mut BrainModel,
    ops: &[BrainOp],
) -> (Vec<BrainOp>, usize, Vec<(usize, u64)>) {
    let cells = model.shape.layer_len();
    let mut initial: BTreeMap<(usize, usize), i8> = BTreeMap::new();
    for op in ops {
        if op.delta == 0 || op.layer >= model.shape.layers || op.index >= cells {
            continue;
        }
        let base = op.layer.saturating_mul(cells).saturating_add(op.index);
        let key = (op.layer, op.index);
        let Some(slot) = model.weights.get_mut(base) else {
            continue;
        };
        initial.entry(key).or_insert(*slot);
        let balanced = i32::from(*slot)
            .saturating_add(op.delta)
            .clamp(WEIGHT_MIN, WEIGHT_MAX);
        *slot = i8::try_from(balanced).unwrap_or(0);
    }
    let mut delta_ops: Vec<BrainOp> = Vec::with_capacity(initial.len());
    let mut delta_checksums: BTreeMap<usize, u64> = BTreeMap::new();
    let mut updates = 0_usize;
    for ((layer, index), old) in initial {
        let base = layer.saturating_mul(cells).saturating_add(index);
        let Some(&now) = model.weights.get(base) else {
            continue;
        };
        let delta = i32::from(now) - i32::from(old);
        if delta != 0 {
            let old_part = u64::from(u8::from_ne_bytes(old.to_ne_bytes()));
            let now_part = u64::from(u8::from_ne_bytes(now.to_ne_bytes()));
            let shift = u32::try_from(index % 8).unwrap_or(0).saturating_mul(8);
            let change = now_part.wrapping_sub(old_part).wrapping_shl(shift);
            let entry = delta_checksums.entry(layer).or_insert(0);
            *entry = entry.wrapping_add(change);
            delta_ops.push(BrainOp {
                layer,
                index,
                delta,
            });
            updates = updates.saturating_add(1);
        }
    }
    (delta_ops, updates, delta_checksums.into_iter().collect())
}

impl BrainGpu {
    fn new() -> Result<Self> {
        let context = GpuContext::new()?;
        let (pipeline, layout) = make_pipeline(&context.device, "brain_train", TRAIN_SHADER);
        let dummy = storage_buffer(&context.device, "brain-dummy", &i32_bytes(&[0_i32]));
        Ok(Self {
            context,
            pipeline,
            layout,
            dummy,
            shape: None,
            layers: Vec::new(),
        })
    }

    fn reset_shape(&mut self, neurons: usize, layers: usize) {
        if self.shape != Some((neurons, layers)) {
            self.shape = Some((neurons, layers));
            self.layers.clear();
            self.layers.resize_with(layers, || None);
        }
    }

    fn ensure_layer(&mut self, model: &BrainModel, layer: usize) -> Result<()> {
        let weights = model.layer(layer);
        let checksum = layer_checksum(weights);
        let resident = self.layers.get(layer).and_then(Option::as_ref);
        if resident.is_some_and(|item| item.checksum == checksum) {
            return Ok(());
        }
        let bytes = weight_bytes(weights);
        let slot = self
            .layers
            .get_mut(layer)
            .ok_or_else(|| NeuroError::Model("gpu brain layer out of range".to_owned()))?;
        if let Some(item) = slot {
            self.context.queue.write_buffer(&item.buffer, 0, &bytes);
            item.checksum = checksum;
        } else {
            let buffer = storage_buffer(&self.context.device, "brain-weights", &bytes);
            *slot = Some(ResidentLayer { buffer, checksum });
        }
        Ok(())
    }

    fn run(
        &mut self,
        model: &mut BrainModel,
        ops: &[BrainOp],
        active: &[usize],
    ) -> Result<BrainTrainReport> {
        self.reset_shape(model.shape.neurons, model.shape.layers);
        for &layer in active {
            self.ensure_layer(model, layer)?;
        }
        let (delta_ops, updates, delta_checksums) = apply_sparse(model, ops);
        let mut total = BrainTrainReport {
            backend: "gpu-wgpu".to_owned(),
            updates,
            spikes: u32::try_from(delta_ops.len()).unwrap_or(u32::MAX),
            ops: 0,
        };
        if delta_ops.is_empty() {
            return Ok(total);
        }
        for batch in active.chunks(GPU_LAYERS) {
            let packed = pack_batch_ops(&delta_ops, batch);
            let count = packed.len() / 2;
            if count == 0 {
                continue;
            }
            self.dispatch_batch(model, batch, &packed, count)?;
            total.ops = total.ops.saturating_add(count);
        }
        for (layer, change) in delta_checksums {
            if let Some(item) = self.layers.get_mut(layer).and_then(Option::as_mut) {
                item.checksum = item.checksum.wrapping_add(change);
            }
        }
        Ok(total)
    }

    fn dispatch_batch(
        &self,
        model: &BrainModel,
        batch: &[usize],
        packed: &[u32],
        count: usize,
    ) -> Result<()> {
        let device = &self.context.device;
        let queue = &self.context.queue;
        let ops_buffer = storage_buffer(device, "brain-ops", &u32_bytes(packed));
        let stats_buffer = storage_buffer(device, "brain-stats", &u32_bytes(&[0_u32; 2]));
        let config_buffer = uniform_buffer(device, "brain-config", 16);
        queue.write_buffer(&config_buffer, 0, &config_bytes(model.shape.neurons, count));
        let bind_group = {
            let buffers: Vec<&wgpu::Buffer> = batch
                .iter()
                .filter_map(|layer| {
                    self.layers
                        .get(*layer)
                        .and_then(Option::as_ref)
                        .map(|item| &item.buffer)
                })
                .collect();
            if buffers.is_empty() {
                return Err(NeuroError::Model("gpu brain batch empty".to_owned()));
            }
            let dummy = &self.dummy;
            let pick = |index: usize| buffers.get(index).copied().unwrap_or(dummy);
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("brain-train-bind"),
                layout: &self.layout,
                entries: &[
                    bind_entry(0, &config_buffer),
                    bind_entry(1, pick(0)),
                    bind_entry(2, pick(1)),
                    bind_entry(3, pick(2)),
                    bind_entry(4, pick(3)),
                    bind_entry(5, &ops_buffer),
                    bind_entry(6, &stats_buffer),
                ],
            })
        };
        let workgroups = usize_to_u32(count.div_ceil(64)).max(1);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("brain-train-encoder"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("brain-train-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(workgroups, 1, 1);
        }
        queue.submit(Some(encoder.finish()));
        let _ = bytes_to_u32(&read_buffer(device, queue, &stats_buffer, 8)?);
        Ok(())
    }
}

pub fn train_gpu(model: &mut BrainModel, ops: &[BrainOp]) -> Result<BrainTrainReport> {
    let active = active_layers(model, ops)?;
    if active.is_empty() {
        return Ok(BrainTrainReport {
            backend: "gpu-wgpu".to_owned(),
            ..BrainTrainReport::default()
        });
    }
    let mut guard = engine_slot()
        .lock()
        .map_err(|_| NeuroError::Model("gpu brain lock poisoned".to_owned()))?;
    let engine = if let Some(engine) = guard.as_mut() {
        engine
    } else {
        guard.insert(BrainGpu::new()?)
    };
    engine.run(model, ops, &active)
}
