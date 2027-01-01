use crate::ids::MirSlotId;
use crate::ir::MirFunction;
use crate::ir::MirInstr;
use crate::opt_hetero_plan::plan_nest;
use crate::opt_hw_model::HwModel;
use crate::opt_polyhedral_cache::{is_rectangular, symbolic_or_large};
use crate::opt_polyhedral_dep::{Domain, LevelDomain, interchange_legal, tiling_legal};
use crate::opt_polyhedral_fusion::try_fusion;
use crate::opt_polyhedral_interchange::apply_interchange;
use crate::opt_polyhedral_nest::{Nest, analyze_nests};
use crate::opt_polyhedral_skew::try_skew;
use crate::opt_polyhedral_tiling::apply_tiles;
use crate::opt_polyhedral_wavefront_emit::try_wavefront;
use crate::opt_range::position_ranges;
use std::collections::HashMap;

const MAX_POLY_INSTRS: usize = 2048;
const MAX_POLY_ACCESSES: usize = 256;

fn within_budget(function: &MirFunction) -> bool {
    let mut instrs = 0_usize;
    let mut accesses = 0_usize;
    for block in &function.blocks {
        instrs = instrs.saturating_add(block.instrs.len());
        if instrs > MAX_POLY_INSTRS {
            return false;
        }
        for instr in &block.instrs {
            if matches!(
                instr,
                MirInstr::Load { .. }
                    | MirInstr::LoadBe { .. }
                    | MirInstr::Store { .. }
                    | MirInstr::StoreBe { .. }
                    | MirInstr::MemCopy { .. }
            ) {
                accesses += 1;
            }
        }
    }
    accesses <= MAX_POLY_ACCESSES
}

pub fn optimize_polyhedral(function: &mut MirFunction) -> bool {
    if !within_budget(function) {
        return false;
    }
    let model = HwModel::detect();
    let topology = bpc_rt::detect_topology();
    let initial = analyze_nests(function);
    let mut changed = try_fusion(function, &initial);
    if changed {
        crate::opt_cfg::remove_unreachable(function);
    }
    let nests = analyze_nests(function);
    if crate::opt_polyhedral_nd::optimize_polyhedral_nd(function) {
        changed = true;
    }
    let nests = if changed {
        analyze_nests(function)
    } else {
        nests
    };
    let options = crate::opt_options::current_options();
    for nest in &nests {
        if nest.levels.is_empty() || !symbolic_or_large(nest) {
            continue;
        }
        if !is_rectangular(nest) {
            if try_skew(function, nest) {
                changed = true;
            }
            continue;
        }
        let domain = build_domain(nest, function);
        let Some(plan) = plan_nest(nest, &domain, &model, &topology) else {
            continue;
        };
        if plan.wavefront && try_wavefront(function, nest, &domain) {
            changed = true;
            continue;
        }
        let tiles = forced_tiles(&plan.tiles, options.force_tile_l1);
        if try_tile_with(function, nest, &domain, &tiles)
            || try_interchange(function, nest, &domain)
        {
            changed = true;
        }
    }
    if changed {
        crate::opt_cfg::remove_unreachable(function);
    }
    changed
}

fn forced_tiles(base: &[i64], forced: Option<usize>) -> Vec<i64> {
    let Some(tile) = forced else {
        return base.to_vec();
    };
    if tile == 0 {
        return Vec::new();
    }
    let value = i64::try_from(tile).unwrap_or(1).max(1);
    if base.is_empty() {
        return vec![value];
    }
    base.iter().map(|_| value).collect()
}

pub fn try_interchange(function: &mut MirFunction, nest: &Nest, domain: &Domain) -> bool {
    let depth = nest.levels.len();
    if depth < 2 || !is_rectangular(nest) {
        return false;
    }
    for inner in (0..depth.saturating_sub(1)).rev() {
        let Some(first) = nest.levels.get(inner) else {
            continue;
        };
        let Some(second) = nest.levels.get(inner + 1) else {
            continue;
        };
        if first.header >= second.header {
            continue;
        }
        if interchange_legal(domain, &nest.accesses, inner) {
            return apply_interchange(function, nest, inner);
        }
    }
    false
}

pub fn build_domain(nest: &Nest, function: &MirFunction) -> Domain {
    let levels: Vec<LevelDomain> = nest
        .levels
        .iter()
        .map(|level| LevelDomain {
            start: level.start_affine.clone(),
            end: level.end_affine.clone(),
        })
        .collect();
    let mut domain = Domain::new(levels, &nest.accesses, HashMap::new());
    let ranges = position_ranges(function);
    let header_ranges = nest
        .levels
        .first()
        .and_then(|level| ranges.get(level.header))
        .and_then(|rows| rows.first());
    let mut bounds = HashMap::new();
    for &reg in &domain.invariants {
        if let Some(range) = header_ranges.and_then(|row| row.get(reg.index()))
            && (range.lo > i64::MIN || range.hi < i64::MAX)
        {
            bounds.insert(reg, (range.lo, range.hi));
        }
    }
    domain.bounds = bounds;
    for (index, slot) in function.slots.iter().enumerate() {
        if slot.disjoint {
            let id = MirSlotId::new(index);
            if crate::opt_qualifier_facts::slot_disjoint(function, id) {
                domain
                    .disjoint_roots
                    .insert(crate::opt_polyhedral_env::Root::Slot(id));
            }
        }
    }
    domain
}

#[cfg(test)]
pub fn try_tile(function: &mut MirFunction, nest: &Nest, domain: &Domain) -> bool {
    if !is_rectangular(nest) || !tiling_legal(domain, &nest.accesses, 0) {
        return false;
    }
    let Some(tiles) = crate::opt_polyhedral_cache::choose_tiles(nest) else {
        return false;
    };
    apply_tiles(function, nest, &tiles)
}

fn try_tile_with(function: &mut MirFunction, nest: &Nest, domain: &Domain, tiles: &[i64]) -> bool {
    if !is_rectangular(nest) || !tiling_legal(domain, &nest.accesses, 0) {
        return false;
    }
    apply_tiles(function, nest, tiles)
}
