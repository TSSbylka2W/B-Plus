use crate::opt_hw_model::HwModel;

pub const MAX_CHUNKS: usize = 4096;
pub const CACHE_LINE_BYTES: i64 = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Device {
    Cpu,
    Simd,
    Gpu,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceProfile {
    pub device: Device,
    pub workers: usize,
    pub lanes: i64,
    pub bandwidth: i64,
}

impl DeviceProfile {
    pub fn cpu() -> Self {
        Self {
            device: Device::Cpu,
            workers: 1,
            lanes: 1,
            bandwidth: 1,
        }
    }

    pub fn simd(model: &HwModel) -> Self {
        let workers = usize::try_from(model.threads).unwrap_or(1).clamp(1, 256);
        Self {
            device: Device::Simd,
            workers,
            lanes: model.simd_lanes.max(1),
            bandwidth: 2,
        }
    }

    pub fn gpu(lanes: i64, workers: usize) -> Self {
        Self {
            device: Device::Gpu,
            workers: workers.clamp(1, 256),
            lanes: lanes.max(1),
            bandwidth: 8,
        }
    }

    pub fn throughput(&self, units: i64) -> i128 {
        let workers = self.workers.clamp(1, 256);
        let units = usize::try_from(units.max(1)).unwrap_or(1);
        let parallel = workers.min(units).max(1);
        i128::try_from(parallel)
            .unwrap_or(1)
            .saturating_mul(i128::from(self.lanes.max(1)))
            .saturating_mul(i128::from(self.bandwidth.max(1)))
    }
}

pub fn candidate_devices(model: &HwModel) -> Vec<DeviceProfile> {
    vec![DeviceProfile::cpu(), DeviceProfile::simd(model)]
}

pub fn devices_for(model: &HwModel) -> Vec<DeviceProfile> {
    let mut devices = candidate_devices(model);
    if let Some(lanes) = configured_gpu_lanes() {
        let workers = usize::try_from(model.threads).unwrap_or(1).clamp(1, 256);
        devices.push(DeviceProfile::gpu(lanes, workers));
    }
    devices
}

fn configured_gpu_lanes() -> Option<i64> {
    std::env::var("BPC_GPU_LANES")
        .ok()
        .and_then(|raw| raw.trim().parse::<i64>().ok())
        .filter(|lanes| *lanes > 0)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Chunk {
    pub start: i64,
    pub len: i64,
    pub node: usize,
    pub worker: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CacheSlice {
    pub level: usize,
    pub bytes: i64,
    pub extent: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HeteroPlan {
    pub device: Device,
    pub tiles: Vec<i64>,
    pub cache: Vec<CacheSlice>,
    pub chunks: Vec<Chunk>,
    pub workers: usize,
    pub nodes: Vec<usize>,
    pub phases: usize,
    pub lanes: i64,
    pub vector_width: i64,
    pub wavefront: bool,
    pub cost: i128,
}

pub fn estimate_cost(
    profile: &DeviceProfile,
    units: i64,
    bytes_per_unit: i64,
    phases: usize,
    nodes: usize,
) -> i128 {
    let throughput = profile.throughput(units);
    let work = i128::from(units.max(1))
        .saturating_mul(i128::from(bytes_per_unit.max(8)))
        .saturating_add(i128::from(CACHE_LINE_BYTES));
    let compute = div_ceil(work, throughput.max(1));
    let barrier = div_ceil(
        i128::try_from(phases.max(2))
            .unwrap_or(2)
            .saturating_mul(i128::try_from(profile.workers.max(1)).unwrap_or(1))
            .saturating_mul(i128::from(CACHE_LINE_BYTES)),
        i128::from(CACHE_LINE_BYTES),
    );
    let remote = if nodes > 1 { compute / 32 } else { 0 };
    compute.saturating_add(barrier).saturating_add(remote)
}

pub fn div_ceil(value: i128, divisor: i128) -> i128 {
    if divisor <= 0 {
        return value.max(1);
    }
    value.max(1).saturating_add(divisor - 1) / divisor
}

#[cfg(test)]
mod tests {
    use super::{Device, DeviceProfile, candidate_devices, estimate_cost};
    use crate::opt_hw_model::HwModel;

    #[test]
    fn simd_profile_beats_scalar_for_large_work() {
        let model = HwModel::detect();
        let profiles = candidate_devices(&model);
        assert_eq!(profiles[0].device, Device::Cpu);
        assert_eq!(profiles[1].device, Device::Simd);
        let scalar = estimate_cost(&profiles[0], 1024, 8, 2, 1);
        let vector = estimate_cost(&profiles[1], 1024, 8, 2, 1);
        assert!(vector <= scalar);
    }

    #[test]
    fn gpu_profile_uses_same_cost_model() {
        let gpu = DeviceProfile::gpu(64, 4);
        assert_eq!(gpu.device, Device::Gpu);
        let cpu_cost = estimate_cost(&DeviceProfile::cpu(), 4096, 8, 2, 2);
        let gpu_cost = estimate_cost(&gpu, 4096, 8, 2, 2);
        assert!(gpu_cost < cpu_cost);
    }
}
