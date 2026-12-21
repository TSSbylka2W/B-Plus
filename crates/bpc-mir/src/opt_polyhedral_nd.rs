use crate::ir::MirFunction;
use crate::opt_polyhedral_affine::Symbol;
use crate::opt_polyhedral_dep::{Domain, interchange_legal};
use crate::opt_polyhedral_interchange::apply_interchange;
use crate::opt_polyhedral_nest::Nest;

pub const MAX_AXES: usize = 5;
pub const MACRO_TILE: i64 = 256;
pub const MICRO_TILE: i64 = 32;
pub const REGISTER_OUTER: i64 = 4;
pub const REGISTER_INNER: i64 = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LoopAxis {
    pub axis: usize,
    pub stride: i128,
    pub unit_stride: bool,
    pub reuse: bool,
}

pub fn analyze_axes(nest: &Nest) -> Vec<LoopAxis> {
    let depth = nest.levels.len();
    let mut axes = Vec::with_capacity(depth);
    for axis in 0..depth {
        let symbol = Symbol::Index(u32::try_from(axis).unwrap_or(u32::MAX));
        let mut stride = 0_i128;
        let mut unit = false;
        let mut reuse = false;
        for access in &nest.accesses {
            let coefficient = access.offset.coefficient(symbol).abs();
            if coefficient > 0 && (stride == 0 || coefficient < stride) {
                stride = coefficient;
            }
            if coefficient == access.width && access.width > 0 {
                unit = true;
            }
            if coefficient == 0 {
                reuse = true;
            }
        }
        axes.push(LoopAxis {
            axis,
            stride,
            unit_stride: unit,
            reuse,
        });
    }
    axes
}

pub fn unit_stride_axis(nest: &Nest) -> Option<usize> {
    let axes = analyze_axes(nest);
    axes.iter()
        .filter(|axis| axis.unit_stride && axis.stride > 0)
        .min_by_key(|axis| axis.stride)
        .map(|axis| axis.axis)
}

pub fn swap_toward_unit_stride(function: &mut MirFunction, nest: &Nest, domain: &Domain) -> bool {
    let depth = nest.levels.len();
    if !(2..=MAX_AXES).contains(&depth) {
        return false;
    }
    let Some(axis) = unit_stride_axis(nest) else {
        return false;
    };
    if axis + 1 >= depth {
        return false;
    }
    if !interchange_legal(domain, &nest.accesses, axis) {
        return false;
    }
    apply_interchange(function, nest, axis)
}

pub fn hierarchical_tiles(axes: &[LoopAxis]) -> Vec<(i64, i64, i64)> {
    axes.iter()
        .enumerate()
        .map(|(position, _)| {
            if position + 1 >= axes.len() {
                (MACRO_TILE, MICRO_TILE, REGISTER_INNER)
            } else if position + 2 >= axes.len() {
                (MACRO_TILE, MICRO_TILE, REGISTER_OUTER)
            } else {
                (MACRO_TILE, MICRO_TILE, 1)
            }
        })
        .collect()
}

pub fn optimize_polyhedral_nd(function: &mut MirFunction) -> bool {
    let mut changed = false;
    for _ in 0..MAX_AXES.saturating_mul(2) {
        let nests = crate::opt_polyhedral_nest::analyze_nests(function);
        let mut swapped = false;
        for nest in &nests {
            if !crate::opt_polyhedral_cache::is_rectangular(nest) {
                continue;
            }
            let domain = crate::opt_polyhedral::build_domain(nest, function);
            if swap_toward_unit_stride(function, nest, &domain) {
                swapped = true;
                break;
            }
        }
        if !swapped {
            break;
        }
        changed = true;
        crate::opt_cfg::remove_unreachable(function);
    }
    changed
}
