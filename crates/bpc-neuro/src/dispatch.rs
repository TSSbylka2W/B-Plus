pub const SINGLE_BATCH_MAX: usize = 1;
pub const GPU_BATCH_THRESHOLD: usize = 32;
pub const AVX2_LANES: usize = 8;
pub const WARP_LANES: usize = 32;
pub const SINGLE_TARGET_MICROS: u32 = 80;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NeuroBackend {
    CpuAvx2,
    GpuPtx,
    GpuSpirv,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BatchClass {
    Single,
    Small,
    Batch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DispatchPlan {
    pub backend: NeuroBackend,
    pub class: BatchClass,
    pub batch: usize,
    pub lanes: usize,
    pub target_micros: u32,
}

pub fn plan(batch: usize) -> DispatchPlan {
    if batch <= SINGLE_BATCH_MAX {
        return DispatchPlan {
            backend: NeuroBackend::CpuAvx2,
            class: BatchClass::Single,
            batch,
            lanes: AVX2_LANES,
            target_micros: SINGLE_TARGET_MICROS,
        };
    }
    if batch < GPU_BATCH_THRESHOLD {
        return DispatchPlan {
            backend: NeuroBackend::CpuAvx2,
            class: BatchClass::Small,
            batch,
            lanes: AVX2_LANES,
            target_micros: batch_target_micros(batch),
        };
    }
    DispatchPlan {
        backend: NeuroBackend::GpuPtx,
        class: BatchClass::Batch,
        batch,
        lanes: WARP_LANES,
        target_micros: batch_target_micros(batch),
    }
}

pub fn batch_target_micros(batch: usize) -> u32 {
    let per_item = batch.max(1).div_ceil(AVX2_LANES).max(1);
    u32::try_from(per_item)
        .unwrap_or(u32::MAX)
        .saturating_mul(10)
        .saturating_add(40)
}

pub fn batch_ranges(batch: usize, workers: usize) -> Vec<(usize, usize)> {
    if batch == 0 || workers == 0 {
        return Vec::new();
    }
    let chunk = batch.div_ceil(workers);
    let mut ranges = Vec::new();
    let mut start = 0_usize;
    while start < batch {
        let end = start.saturating_add(chunk).min(batch);
        ranges.push((start, end));
        start = end;
    }
    ranges
}

pub fn execute_batch<T, F>(batch: usize, mut task: F) -> (DispatchPlan, Vec<T>)
where
    F: FnMut(usize) -> T,
{
    let chosen = plan(batch);
    let results = (0..batch).map(&mut task).collect();
    (chosen, results)
}

pub fn backend_label(backend: NeuroBackend) -> &'static str {
    match backend {
        NeuroBackend::CpuAvx2 => "cpu-avx2-l3",
        NeuroBackend::GpuPtx => "gpu-ptx-sm120",
        NeuroBackend::GpuSpirv => "gpu-spirv",
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BatchClass, GPU_BATCH_THRESHOLD, NeuroBackend, SINGLE_TARGET_MICROS, batch_ranges,
        execute_batch, plan,
    };

    #[test]
    fn single_inference_runs_on_cpu_l3_path() {
        let chosen = plan(1);
        assert_eq!(chosen.backend, NeuroBackend::CpuAvx2);
        assert_eq!(chosen.class, BatchClass::Single);
        assert_eq!(chosen.target_micros, SINGLE_TARGET_MICROS);
    }

    #[test]
    fn batch_training_dispatches_to_gpu_path() {
        let chosen = plan(GPU_BATCH_THRESHOLD);
        assert_eq!(chosen.backend, NeuroBackend::GpuPtx);
        assert_eq!(chosen.class, BatchClass::Batch);
        assert_eq!(chosen.lanes, super::WARP_LANES);
        let small = plan(8);
        assert_eq!(small.backend, NeuroBackend::CpuAvx2);
        assert_eq!(small.class, BatchClass::Small);
    }

    #[test]
    fn batch_helpers_partition_work() {
        let ranges = batch_ranges(70, 4);
        assert_eq!(ranges.len(), 4);
        assert_eq!(ranges.first().copied(), Some((0, 18)));
        let (chosen, values) = execute_batch(4, |index| index * 2);
        assert_eq!(chosen.batch, 4);
        assert_eq!(values, vec![0, 2, 4, 6]);
    }
}
