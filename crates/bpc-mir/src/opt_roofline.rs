use crate::ir::{MirFunction, MirInstr};
use crate::opt_hw_model::HwModel;
use crate::opt_polyhedral_env::Root;
use crate::opt_polyhedral_nest::{Nest, analyze_nests};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use std::collections::HashSet;

const MILLI: u128 = 1_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoundVerdict {
    MemoryBoundL1,
    MemoryBoundL2,
    ComputeBoundAlu,
    ComputeBoundSimd,
}

impl BoundVerdict {
    pub fn label(self) -> &'static str {
        match self {
            Self::MemoryBoundL1 => "memory-bound (L1)",
            Self::MemoryBoundL2 => "memory-bound (L2)",
            Self::ComputeBoundAlu => "compute-bound (ALU)",
            Self::ComputeBoundSimd => "compute-bound (SIMD)",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RooflineModel {
    pub alu_peak: i64,
    pub simd_peak: i64,
    pub l1_bandwidth: i64,
    pub l2_bandwidth: i64,
    pub l1_bytes: i64,
    pub l2_bytes: i64,
}

impl RooflineModel {
    pub fn detect() -> Self {
        Self::from_hw(&HwModel::detect())
    }

    pub fn from_hw(hw: &HwModel) -> Self {
        let lanes = hw.simd_lanes.max(1);
        let alu_peak = 4_i64;
        let simd_peak = alu_peak.saturating_mul(lanes);
        let l1_bandwidth = hw.bank_bytes.max(32);
        let l2_bandwidth = (l1_bandwidth / 2).max(16);
        Self {
            alu_peak,
            simd_peak,
            l1_bandwidth,
            l2_bandwidth,
            l1_bytes: hw.l1_bytes,
            l2_bytes: hw.l2_bytes,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RooflinePoint {
    pub intensity_milli: u64,
    pub peak_flops_per_cycle_milli: u64,
    pub verdict: BoundVerdict,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RooflineReport {
    pub function: String,
    pub depth: usize,
    pub flops: u64,
    pub bytes: u64,
    pub working_set_bytes: u64,
    pub intensity_milli: u64,
    pub peak_flops_per_cycle_milli: u64,
    pub verdict: BoundVerdict,
}

fn clamp_u64(value: u128) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn non_negative(value: i64) -> u128 {
    u128::try_from(value.max(0)).unwrap_or(0)
}

pub fn evaluate_roofline(
    model: &RooflineModel,
    flops: u64,
    bytes: u64,
    working_set_bytes: u64,
) -> RooflinePoint {
    let flops_wide = u128::from(flops);
    let bytes_wide = u128::from(bytes.max(1));
    let intensity = flops_wide.saturating_mul(MILLI) / bytes_wide;
    let alu = non_negative(model.alu_peak);
    let simd = non_negative(model.simd_peak.max(model.alu_peak));
    let l1_capacity = non_negative(model.l1_bytes);
    let use_l1 = u128::from(working_set_bytes) <= l1_capacity;
    let bandwidth = if use_l1 {
        non_negative(model.l1_bandwidth)
    } else {
        non_negative(model.l2_bandwidth)
    };
    let memory_roof = flops_wide.saturating_mul(bandwidth).saturating_mul(MILLI) / bytes_wide;
    let alu_milli = alu.saturating_mul(MILLI);
    let simd_milli = simd.saturating_mul(MILLI);
    let (verdict, peak) = if memory_roof <= alu_milli {
        let verdict = if use_l1 {
            BoundVerdict::MemoryBoundL1
        } else {
            BoundVerdict::MemoryBoundL2
        };
        (verdict, memory_roof)
    } else if memory_roof <= simd_milli {
        (BoundVerdict::ComputeBoundAlu, alu_milli)
    } else {
        (BoundVerdict::ComputeBoundSimd, simd_milli)
    };
    RooflinePoint {
        intensity_milli: clamp_u64(intensity),
        peak_flops_per_cycle_milli: clamp_u64(peak),
        verdict,
    }
}

fn is_flop(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Remainder
    )
}

fn count_body_flops(function: &MirFunction, block_index: usize) -> u64 {
    let Some(block) = function.blocks.get(block_index) else {
        return 0;
    };
    let mut flops = 0_u64;
    for instr in &block.instrs {
        match instr {
            MirInstr::Binary { op, .. } if is_flop(*op) => flops = flops.saturating_add(1),
            MirInstr::Unary {
                op: UnaryOp::Negate,
                ..
            } => flops = flops.saturating_add(1),
            _ => {}
        }
    }
    flops
}

fn nest_bytes(nest: &Nest) -> u64 {
    let mut bytes = 0_u64;
    for access in &nest.accesses {
        let width = u64::try_from(access.width.max(0)).unwrap_or(0);
        bytes = bytes.saturating_add(width);
    }
    bytes
}

fn nest_working_set(function: &MirFunction, nest: &Nest) -> u64 {
    let mut roots = HashSet::new();
    for access in &nest.accesses {
        roots.insert(access.root);
    }
    let mut total = 0_u64;
    for root in roots {
        if let Root::Slot(slot) = root
            && let Some(info) = function.slots.get(slot.index())
        {
            total = total.saturating_add(u64::from(info.bytes));
        }
    }
    if total == 0 {
        total = nest_bytes(nest);
    }
    total
}

fn report_for_nest(
    function: &MirFunction,
    nest: &Nest,
    model: &RooflineModel,
) -> Option<RooflineReport> {
    let depth = nest.levels.len();
    let body = nest.levels.last()?.body;
    let flops = count_body_flops(function, body);
    let bytes = nest_bytes(nest);
    if flops == 0 && bytes == 0 {
        return None;
    }
    let working_set_bytes = nest_working_set(function, nest);
    let point = evaluate_roofline(model, flops, bytes, working_set_bytes);
    Some(RooflineReport {
        function: function.name.clone(),
        depth,
        flops,
        bytes,
        working_set_bytes,
        intensity_milli: point.intensity_milli,
        peak_flops_per_cycle_milli: point.peak_flops_per_cycle_milli,
        verdict: point.verdict,
    })
}

pub fn analyze_roofline(function: &MirFunction, model: &RooflineModel) -> Vec<RooflineReport> {
    let nests = analyze_nests(function);
    nests
        .iter()
        .filter_map(|nest| report_for_nest(function, nest, model))
        .collect()
}
