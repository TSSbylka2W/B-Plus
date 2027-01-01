use std::thread;

pub const AXIS_THREADS: usize = 0;
pub const AXIS_L3_L2: usize = 1;
pub const AXIS_REGISTERS: usize = 3;
pub const AXIS_SIMD: usize = 4;
pub const AXIS_PIPELINE: usize = 5;
pub const AXIS_BANKS: usize = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Axis {
    pub name: &'static str,
    pub units: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HwModel {
    pub threads: i64,
    pub l3_bytes: i64,
    pub l2_bytes: i64,
    pub l1_bytes: i64,
    pub registers: i64,
    pub simd_lanes: i64,
    pub pipeline_depth: i64,
    pub bank_bytes: i64,
}

fn detect_simd_lanes() -> i64 {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        if std::arch::is_x86_feature_detected!("avx512f") {
            8
        } else if std::arch::is_x86_feature_detected!("avx2")
            || std::arch::is_x86_feature_detected!("avx")
        {
            4
        } else if std::arch::is_x86_feature_detected!("sse2") {
            2
        } else {
            1
        }
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    {
        4
    }
}

const DEFAULT_L1_BYTES: i64 = 32 << 10;
const DEFAULT_L2_BYTES: i64 = 512 << 10;
const DEFAULT_L3_BYTES: i64 = 16 << 20;

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn cpuid_leaf(leaf: u32) -> std::arch::x86_64::CpuidResult {
    std::arch::x86_64::__cpuid(leaf)
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn cpuid_count(leaf: u32, subleaf: u32) -> std::arch::x86_64::CpuidResult {
    std::arch::x86_64::__cpuid_count(leaf, subleaf)
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn is_amd() -> bool {
    let leaf = cpuid_leaf(0);
    let vendor = [leaf.ebx, leaf.edx, leaf.ecx];
    vendor == [0x6874_7541, 0x6974_6e65, 0x444d_4163]
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn amd_caches() -> Option<(i64, i64, i64)> {
    let max_extended = cpuid_leaf(0x8000_0000).eax;
    if max_extended < 0x8000_0006 {
        return None;
    }
    let l1 = cpuid_leaf(0x8000_0005);
    let l2_l3 = cpuid_leaf(0x8000_0006);
    let l1_kb = i64::from((l1.ecx >> 24) & 0xff);
    let l2_kb = i64::from((l2_l3.ecx >> 16) & 0xffff);
    let l3_kb = i64::from((l2_l3.edx >> 18) & 0x3fff) * 512;
    let pick = |kb: i64, default: i64| {
        if kb > 0 && kb <= 1 << 20 {
            kb << 10
        } else {
            default
        }
    };
    Some((
        pick(l1_kb, DEFAULT_L1_BYTES),
        pick(l2_kb, DEFAULT_L2_BYTES),
        pick(l3_kb, DEFAULT_L3_BYTES),
    ))
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn intel_caches() -> Option<(i64, i64, i64)> {
    let max_basic = cpuid_leaf(0).eax;
    if max_basic < 4 {
        return None;
    }
    let mut l1 = 0_i64;
    let mut l2 = 0_i64;
    let mut l3 = 0_i64;
    for subleaf in 0..16_u32 {
        let leaf = cpuid_count(4, subleaf);
        let kind = leaf.eax & 0x1f;
        if kind == 0 {
            break;
        }
        let level = (leaf.eax >> 5) & 0x7;
        if kind != 1 && kind != 3 {
            continue;
        }
        let line = i64::from((leaf.ebx & 0xfff) + 1);
        let partitions = i64::from(((leaf.ebx >> 12) & 0x3ff) + 1);
        let ways = i64::from(((leaf.ebx >> 22) & 0x3ff) + 1);
        let sets = i64::from(leaf.ecx) + 1;
        let bytes = line
            .saturating_mul(partitions)
            .saturating_mul(ways)
            .saturating_mul(sets);
        if bytes <= 0 || bytes > (1 << 30) {
            continue;
        }
        match level {
            1 if l1 == 0 => l1 = bytes,
            2 if l2 == 0 => l2 = bytes,
            3 if l3 == 0 => l3 = bytes,
            _ => {}
        }
    }
    (l1 > 0 || l2 > 0 || l3 > 0).then_some((
        if l1 > 0 { l1 } else { DEFAULT_L1_BYTES },
        if l2 > 0 { l2 } else { DEFAULT_L2_BYTES },
        if l3 > 0 { l3 } else { DEFAULT_L3_BYTES },
    ))
}

fn round_power_two(value: i64) -> i64 {
    if value <= 1 {
        return 1;
    }
    let mut result = 1_i64;
    while result < value && result < (1 << 30) {
        result <<= 1;
    }
    result
}

fn normalize_caches(l1: i64, l2: i64, l3: i64) -> (i64, i64, i64) {
    let l1 = round_power_two(l1.max(1));
    let l2 = round_power_two(l2.max(l1));
    let l3 = round_power_two(l3.max(l2));
    (l1, l2, l3)
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub fn detect_cache_sizes() -> (i64, i64, i64) {
    let sizes = if is_amd() {
        amd_caches()
    } else {
        intel_caches().or_else(amd_caches)
    };
    let (l1, l2, l3) = sizes.unwrap_or((DEFAULT_L1_BYTES, DEFAULT_L2_BYTES, DEFAULT_L3_BYTES));
    normalize_caches(l1, l2, l3)
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
pub fn detect_cache_sizes() -> (i64, i64, i64) {
    normalize_caches(DEFAULT_L1_BYTES, DEFAULT_L2_BYTES, DEFAULT_L3_BYTES)
}

fn override_lanes(detected: i64) -> i64 {
    match crate::opt_options::current_options().force_lanes {
        Some(lanes) if lanes > 0 => i64::try_from(lanes).unwrap_or(detected).max(1),
        _ => detected,
    }
}

impl HwModel {
    pub fn detect() -> Self {
        let threads = thread::available_parallelism().map_or(1, |value| value.get());
        let threads = i64::try_from(threads).unwrap_or(1).clamp(1, 256);
        let (l1_bytes, l2_bytes, l3_bytes) = detect_cache_sizes();
        Self {
            threads,
            l3_bytes,
            l2_bytes,
            l1_bytes,
            registers: 16,
            simd_lanes: override_lanes(detect_simd_lanes()),
            pipeline_depth: 4,
            bank_bytes: 64,
        }
    }

    pub fn axes(&self) -> [Axis; 7] {
        [
            Axis {
                name: "threads",
                units: self.threads,
            },
            Axis {
                name: "l3_l2_bytes",
                units: self.l2_bytes,
            },
            Axis {
                name: "l1d_bytes",
                units: self.l1_bytes,
            },
            Axis {
                name: "vector_registers",
                units: self.registers,
            },
            Axis {
                name: "simd_lanes",
                units: self.simd_lanes,
            },
            Axis {
                name: "pipeline_depth",
                units: self.pipeline_depth,
            },
            Axis {
                name: "bank_bytes",
                units: self.bank_bytes,
            },
        ]
    }

    pub fn l1_budget(&self, roots: i64, lane_bytes: i64) -> i64 {
        let half = self.l1_bytes / 2;
        let per_root = half / roots.max(1);
        let lanes = self.simd_lanes.max(1);
        let raw = per_root / lane_bytes.max(1) / lanes;
        (raw * lanes).max(lanes)
    }

    pub fn register_block(&self, roots: i64) -> i64 {
        let lanes = self.simd_lanes.max(1);
        (self.registers / (lanes * roots.max(1))).clamp(1, 8)
    }
}
