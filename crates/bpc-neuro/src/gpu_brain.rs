use crate::brain_model::BrainModel;
use crate::gpu_snn_io::{
    GpuContext, bind_entry, bytes_to_u32, make_pipeline, read_buffer, storage_buffer, u32_bytes,
    uniform_buffer, weight_bytes,
};
use crate::snn_trainer_types::{WEIGHT_MAX, WEIGHT_MIN};
use crate::{NeuroError, Result, usize_to_u32};

pub const GPU_LAYERS: usize = 4;
const TRAIN_SHADER: &str = include_str!("brain_train.wgsl");

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BrainOp {
    pub layer: usize,
    pub index: usize,
    pub delta: i32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BrainTrainReport {
    pub backend: String,
    pub updates: usize,
    pub spikes: u32,
    pub ops: usize,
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

fn pack_ops(model: &BrainModel, ops: &[BrainOp]) -> Result<Vec<u32>> {
    let cells = model
        .shape
        .neurons
        .checked_mul(model.shape.neurons)
        .ok_or_else(|| NeuroError::Model("brain op cell overflow".to_owned()))?;
    let mut packed = Vec::with_capacity(ops.len().saturating_mul(2));
    for op in ops {
        if op.delta == 0 {
            continue;
        }
        if op.layer >= model.shape.layers || op.layer >= GPU_LAYERS || op.index >= cells {
            return Err(NeuroError::Model("brain op out of range".to_owned()));
        }
        let index = usize_to_u32(op.index) & 0x00ff_ffff;
        let layer = usize_to_u32(op.layer) << 24;
        packed.push(index | layer);
        packed.push(u32::from_ne_bytes(op.delta.to_ne_bytes()));
    }
    Ok(packed)
}

fn store_layer(model: &mut BrainModel, layer: usize, bytes: &[u8]) -> usize {
    let target = model.layer_mut(layer);
    let mut updates = 0_usize;
    for (slot, chunk) in target.iter_mut().zip(bytes.as_chunks::<4>().0) {
        let raw = i32::from_le_bytes(*chunk);
        let next = i8::try_from(raw.clamp(WEIGHT_MIN, WEIGHT_MAX)).unwrap_or(0);
        if next != *slot {
            *slot = next;
            updates = updates.saturating_add(1);
        }
    }
    updates
}

fn train_gpu(model: &mut BrainModel, ops: &[BrainOp]) -> Result<BrainTrainReport> {
    let packed = pack_ops(model, ops)?;
    let count = packed.len() / 2;
    if count == 0 {
        return Ok(BrainTrainReport {
            backend: "gpu-wgpu".to_owned(),
            ..BrainTrainReport::default()
        });
    }
    let context = GpuContext::new()?;
    let device = &context.device;
    let queue = &context.queue;
    let (pipeline, layout) = make_pipeline(device, "brain_train", TRAIN_SHADER);
    let mut weight_buffers = Vec::with_capacity(GPU_LAYERS);
    for layer in 0..GPU_LAYERS {
        let bytes = if layer < model.shape.layers {
            weight_bytes(model.layer(layer))
        } else {
            vec![0_u8; 4]
        };
        weight_buffers.push(storage_buffer(device, "brain-weights", &bytes));
    }
    let ops_buffer = storage_buffer(device, "brain-ops", &u32_bytes(&packed));
    let stats_buffer = storage_buffer(device, "brain-stats", &u32_bytes(&[0_u32; 2]));
    let config_buffer = uniform_buffer(device, "brain-config", 16);
    queue.write_buffer(&config_buffer, 0, &config_bytes(model.shape.neurons, count));
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("brain-train-bind"),
        layout: &layout,
        entries: &[
            bind_entry(0, &config_buffer),
            bind_entry(1, &weight_buffers[0]),
            bind_entry(2, &weight_buffers[1]),
            bind_entry(3, &weight_buffers[2]),
            bind_entry(4, &weight_buffers[3]),
            bind_entry(5, &ops_buffer),
            bind_entry(6, &stats_buffer),
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("brain-train-encoder"),
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("brain-train-pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.dispatch_workgroups(usize_to_u32(count.div_ceil(64)).max(1), 1, 1);
    }
    queue.submit(Some(encoder.finish()));
    let stats_bytes = read_buffer(device, queue, &stats_buffer, 8)?;
    let stats = bytes_to_u32(&stats_bytes);
    let mut updates = 0_usize;
    let cells = model.shape.layer_len();
    let size = u64::try_from(cells.saturating_mul(4)).unwrap_or(0);
    for (layer, buffer) in weight_buffers.iter().enumerate().take(model.shape.layers) {
        let bytes = read_buffer(device, queue, buffer, size)?;
        updates = updates.saturating_add(store_layer(model, layer, &bytes));
    }
    Ok(BrainTrainReport {
        backend: "gpu-wgpu".to_owned(),
        updates,
        spikes: stats.get(1).copied().unwrap_or(0),
        ops: count,
    })
}

pub fn train_cpu(model: &mut BrainModel, ops: &[BrainOp]) -> BrainTrainReport {
    let cells = model.shape.layer_len();
    let mut updates = 0_usize;
    let mut spikes = 0_u32;
    for op in ops {
        if op.delta == 0 || op.layer >= model.shape.layers || op.index >= cells {
            continue;
        }
        let base = op.layer.saturating_mul(cells).saturating_add(op.index);
        if let Some(slot) = model.weights.get_mut(base) {
            let balanced = i32::from(*slot)
                .saturating_add(op.delta)
                .clamp(WEIGHT_MIN, WEIGHT_MAX);
            let next = i8::try_from(balanced).unwrap_or(0);
            if next != *slot {
                *slot = next;
                updates = updates.saturating_add(1);
            }
        }
        spikes = spikes.saturating_add(1);
    }
    BrainTrainReport {
        backend: "cpu-reference".to_owned(),
        updates,
        spikes,
        ops: ops.len(),
    }
}

pub fn train_brain(model: &mut BrainModel, ops: &[BrainOp]) -> BrainTrainReport {
    if model.shape.layers <= GPU_LAYERS
        && model.shape.neurons >= 256
        && let Ok(report) = train_gpu(model, ops)
    {
        return report;
    }
    train_cpu(model, ops)
}

#[cfg(test)]
mod tests {
    use super::{BrainOp, train_brain};
    use crate::brain_model::{BrainModel, BrainShape};

    #[test]
    fn updates_layered_brain_weights() {
        let shape = BrainShape::new(8, 2).expect("shape");
        let mut model = BrainModel::new(shape).expect("model");
        let before = model.weights.clone();
        let ops = vec![
            BrainOp { layer: 0, index: 0, delta: 5 },
            BrainOp { layer: 1, index: 63, delta: -3 },
        ];
        let report = train_brain(&mut model, &ops);
        assert_eq!(report.updates, 2);
        assert_eq!(report.spikes, 2);
        assert_ne!(before, model.weights);
    }
}
