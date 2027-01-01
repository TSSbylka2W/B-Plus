use std::fmt::{Display, Formatter};

pub const PCIE_GB_PER_SECOND: f64 = 16.0;
pub const LAUNCH_OVERHEAD_MS: f64 = 0.03;
pub const CPU_MS_PER_ELEMENT: f64 = 0.000_001;
pub const GPU_MS_PER_ELEMENT: f64 = 0.000_000_01;

const MS_PER_SECOND: f64 = 1_000.0;
const BYTES_PER_GB: f64 = 1_000_000_000.0;
const GPU_FULL_SHARE: f64 = 0.9;
const MIN_SPLIT_PERCENT: u8 = 5;
const MAX_SPLIT_PERCENT: u8 = 95;
const MIN_SPLIT_SHARE: f64 = 0.05;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TargetDevice {
    #[default]
    Cpu,
    Gpu,
    HybridSplit {
        gpu_percent: u8,
    },
}

impl TargetDevice {
    pub fn is_gpu(self) -> bool {
        matches!(self, Self::Gpu | Self::HybridSplit { .. })
    }
}

impl Display for TargetDevice {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cpu => formatter.write_str("cpu"),
            Self::Gpu => formatter.write_str("gpu"),
            Self::HybridSplit { gpu_percent } => write!(formatter, "hybrid:{gpu_percent}"),
        }
    }
}

const U32_LIMIT: f64 = 4_294_967_296.0;

fn to_f64(value: u64) -> f64 {
    let high = u32::try_from(value >> 32).unwrap_or(0);
    let low = u32::try_from(value & 0xffff_ffff).unwrap_or(0);
    f64::from(high).mul_add(U32_LIMIT, f64::from(low))
}

pub fn pcie_transfer_ms(bytes: u64) -> f64 {
    to_f64(bytes) * MS_PER_SECOND / (PCIE_GB_PER_SECOND * BYTES_PER_GB)
}

fn nearest_percent(share: f64) -> u8 {
    let mut best = MIN_SPLIT_PERCENT;
    let mut best_error = f64::INFINITY;
    for percent in MIN_SPLIT_PERCENT..=MAX_SPLIT_PERCENT {
        let error = (f64::from(percent) / 100.0 - share).abs();
        if error < best_error {
            best_error = error;
            best = percent;
        }
    }
    best
}

pub fn route_loop(
    work: u64,
    bytes: u64,
    cpu_ms_per_work: f64,
    gpu_ms_per_work: f64,
) -> TargetDevice {
    let units = to_f64(work);
    let cpu_ms = units * cpu_ms_per_work.max(0.0);
    let kernel_ms = units * gpu_ms_per_work.max(0.0);
    let overhead_ms = pcie_transfer_ms(bytes).mul_add(2.0, LAUNCH_OVERHEAD_MS);
    if overhead_ms + kernel_ms >= cpu_ms {
        return TargetDevice::Cpu;
    }
    let denominator = cpu_ms + kernel_ms;
    let share = if denominator > 0.0 {
        ((cpu_ms - overhead_ms) / denominator).clamp(0.0, 1.0)
    } else {
        0.0
    };
    if share >= GPU_FULL_SHARE {
        return TargetDevice::Gpu;
    }
    if share <= MIN_SPLIT_SHARE {
        return TargetDevice::Cpu;
    }
    TargetDevice::HybridSplit {
        gpu_percent: nearest_percent(share),
    }
}

pub fn estimate_route(work: u64, bytes: u64) -> TargetDevice {
    route_loop(work, bytes, CPU_MS_PER_ELEMENT, GPU_MS_PER_ELEMENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_loop_stays_on_cpu() {
        assert_eq!(estimate_route(640, 80), TargetDevice::Cpu);
    }

    #[test]
    fn hot_loop_routes_to_gpu() {
        assert_eq!(estimate_route(1_000_000, 80), TargetDevice::Gpu);
    }

    #[test]
    fn pcie_heavy_loop_stays_on_cpu() {
        assert_eq!(estimate_route(10_000_000, 100_000_000), TargetDevice::Cpu);
    }

    #[test]
    fn mid_share_emits_hybrid_split() {
        let device = estimate_route(100_000, 1_600);
        assert!(
            matches!(device, TargetDevice::HybridSplit { .. }),
            "{device}"
        );
        if let TargetDevice::HybridSplit { gpu_percent } = device {
            assert!((MIN_SPLIT_PERCENT..=MAX_SPLIT_PERCENT).contains(&gpu_percent));
        }
    }

    #[test]
    fn pcie_transfer_matches_bandwidth() {
        let ms = pcie_transfer_ms(16_000_000);
        assert!((ms - 1.0).abs() < 0.000_001, "{ms}");
    }
}
