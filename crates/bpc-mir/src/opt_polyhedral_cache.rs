use crate::opt_polyhedral_affine::{Affine, Symbol};
use crate::opt_polyhedral_nest::Nest;
use std::collections::HashSet;

pub const L1_BYTES: i128 = 32_768;
pub const L2_BYTES: i128 = 524_288;
pub const AVX2_I64_LANES: i128 = 4;
pub const I64_BYTES: i128 = 8;
const MAX_INNER_TILE: i128 = 64;
const MAX_OUTER_TILE: i128 = 64;

pub fn is_rectangular(nest: &Nest) -> bool {
    nest.levels.iter().all(|level| {
        has_no_index_terms(&level.start_affine) && has_no_index_terms(&level.end_affine)
    })
}

fn has_no_index_terms(expr: &Affine) -> bool {
    expr.terms()
        .all(|(symbol, _)| !matches!(symbol, Symbol::Index(_)))
}

pub fn symbolic_or_large(nest: &Nest) -> bool {
    let mut product: i128 = 1;
    for level in &nest.levels {
        let Some(start) = constant_value(&level.start_affine) else {
            return true;
        };
        let Some(end) = constant_value(&level.end_affine) else {
            return true;
        };
        let trips = end.saturating_sub(start).max(0);
        if trips == 0 {
            return false;
        }
        product = product.saturating_mul(trips);
        if product > 64 {
            return true;
        }
    }
    false
}

fn constant_value(expr: &Affine) -> Option<i128> {
    expr.as_constant()
}

pub fn distinct_roots(accesses: &[crate::opt_polyhedral_env::Access]) -> i128 {
    let mut roots = HashSet::new();
    for access in accesses {
        roots.insert(access.root);
    }
    i128::try_from(roots.len()).unwrap_or(1).max(1)
}

pub fn stride_for_level(nest: &Nest, level: usize) -> i128 {
    let mut stride: i128 = 0;
    for access in &nest.accesses {
        let coefficient = access
            .offset
            .coefficient(Symbol::Index(u32::try_from(level).unwrap_or(u32::MAX)));
        let magnitude = coefficient.abs();
        if magnitude > stride {
            stride = magnitude;
        }
    }
    if stride < I64_BYTES {
        I64_BYTES
    } else {
        stride
    }
}

pub fn tier_cap(hierarchy: &[(i64, i64, i64)], level: usize) -> i128 {
    hierarchy.get(level).map_or(MAX_OUTER_TILE, |axis| {
        let macro_bound = i128::from(axis.0);
        let micro = i128::from(axis.1);
        let registers = i128::from(axis.2.max(1));
        macro_bound.min(micro.saturating_mul(registers)).max(1)
    })
}

#[cfg(test)]
pub fn choose_tiles(nest: &Nest) -> Option<Vec<i64>> {
    choose_tiles_with_cache(nest, L1_BYTES, L2_BYTES)
}

pub fn choose_tiles_with_cache(nest: &Nest, l1_bytes: i128, l2_bytes: i128) -> Option<Vec<i64>> {
    let depth = nest.levels.len();
    if !(2..=5).contains(&depth) {
        return None;
    }
    let roots = distinct_roots(&nest.accesses);
    let last = depth.checked_sub(1)?;
    let l1_bytes = l1_bytes.max(L1_BYTES);
    let l2_bytes = l2_bytes.max(L2_BYTES);
    let budget_l1 = l1_bytes / 2 / roots;
    let inner_stride = stride_for_level(nest, last);
    let inner_raw = budget_l1 / inner_stride.max(I64_BYTES);
    let hierarchy =
        crate::opt_polyhedral_nd::hierarchical_tiles(&crate::opt_polyhedral_nd::analyze_axes(nest));
    let inner_bound = tier_cap(&hierarchy, last).min(MAX_INNER_TILE);
    let inner_tile = align_down(inner_raw, AVX2_I64_LANES)
        .clamp(AVX2_I64_LANES, MAX_INNER_TILE)
        .min(inner_bound.max(1));
    let budget_l2 = l2_bytes / 2 / roots;
    let mut tiles = vec![0_i64; depth];
    tiles[last] = i64::try_from(inner_tile).ok()?;
    let mut inner_extent = inner_tile.saturating_mul(inner_stride).max(1);
    for level in (0..last).rev() {
        let stride = stride_for_level(nest, level);
        let raw = budget_l2 / stride.max(I64_BYTES).max(1);
        let chosen = align_down(raw, AVX2_I64_LANES)
            .clamp(1, MAX_OUTER_TILE)
            .min((budget_l2 / inner_extent.max(1)).max(AVX2_I64_LANES));
        let aligned = align_down(chosen, AVX2_I64_LANES)
            .max(AVX2_I64_LANES)
            .min(tier_cap(&hierarchy, level));
        tiles[level] = i64::try_from(aligned).ok()?;
        inner_extent = inner_extent.saturating_mul(aligned);
    }
    Some(tiles)
}

fn align_down(value: i128, alignment: i128) -> i128 {
    if alignment <= 1 {
        return value.max(0);
    }
    value.div_euclid(alignment).saturating_mul(alignment).max(0)
}
