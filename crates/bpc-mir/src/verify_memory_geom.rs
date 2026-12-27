use crate::ir::MirFunction;
use crate::ir::MirProgram;
use crate::opt_polyhedral_affine::{Affine, Symbol};
use crate::opt_polyhedral_env::Root;
use crate::opt_polyhedral_nest::Nest;
use std::collections::HashMap;

pub type InvariantRanges = HashMap<usize, (i128, i128)>;

pub const CACHE_LINE: i128 = 64;

pub struct Geometry {
    pub bytes: i128,
    pub align: i128,
}

#[derive(Clone, Copy)]
pub struct Bounds {
    pub min: i128,
    pub max: i128,
}

#[derive(Clone)]
pub struct Region {
    pub root: Root,
    pub span: Bounds,
    pub width: i128,
    pub write: bool,
}

pub fn invariant_ranges(function: &MirFunction) -> InvariantRanges {
    let mut ranges = HashMap::new();
    for (param, hint) in function.params.iter().zip(&function.param_ranges) {
        if let Some((lo, hi)) = hint
            && lo <= hi
        {
            ranges.insert(param.index(), (i128::from(*lo), i128::from(*hi)));
        }
    }
    ranges
}

pub fn root_geometry(program: &MirProgram, function: &MirFunction, root: Root) -> Option<Geometry> {
    match root {
        Root::Slot(slot) => {
            let item = function.slots.get(slot.index())?;
            Some(Geometry {
                bytes: i128::from(item.bytes),
                align: i128::from(item.align.max(1)),
            })
        }
        Root::Global(global) => {
            let item = program.globals.iter().find(|entry| entry.id == global)?;
            Some(Geometry {
                bytes: i128::from(item.bytes),
                align: i128::from(item.align.max(1)),
            })
        }
    }
}

pub fn bounded_levels(nest: &Nest, invariants: &InvariantRanges) -> Option<Vec<(i128, i128)>> {
    let mut ranges = Vec::with_capacity(nest.levels.len());
    for level in &nest.levels {
        let start = invariant_span(&level.start_affine, invariants)?;
        let end = invariant_span(&level.end_affine, invariants)?;
        if start.min > end.max - 1 {
            return None;
        }
        ranges.push((start.min, end.max - 1));
    }
    (!ranges.is_empty()).then_some(ranges)
}

fn invariant_span(offset: &Affine, invariants: &InvariantRanges) -> Option<Bounds> {
    let mut minimum = offset.constant_value();
    let mut maximum = minimum;
    for (symbol, coefficient) in offset.terms() {
        let Symbol::Invariant(reg) = symbol else {
            return None;
        };
        let &(low, high) = invariants.get(&reg.index())?;
        let first = coefficient.checked_mul(low)?;
        let second = coefficient.checked_mul(high)?;
        minimum = minimum.checked_add(first.min(second))?;
        maximum = maximum.checked_add(first.max(second))?;
    }
    Some(Bounds {
        min: minimum,
        max: maximum,
    })
}

pub fn affine_span(
    offset: &Affine,
    levels: &[(i128, i128)],
    invariants: &InvariantRanges,
) -> Option<Bounds> {
    let mut minimum = offset.constant_value();
    let mut maximum = minimum;
    for (symbol, coefficient) in offset.terms() {
        let (low, high) = match symbol {
            Symbol::Index(index) => *levels.get(index as usize)?,
            Symbol::Invariant(reg) => *invariants.get(&reg.index())?,
        };
        if low > high {
            return None;
        }
        let first = coefficient.checked_mul(low)?;
        let second = coefficient.checked_mul(high)?;
        minimum = minimum.checked_add(first.min(second))?;
        maximum = maximum.checked_add(first.max(second))?;
    }
    Some(Bounds {
        min: minimum,
        max: maximum,
    })
}

pub fn alignment_of(offset: &Affine, base_align: i128) -> i128 {
    let mut divisor = base_align.abs().max(1);
    let constant = i128::try_from(offset.constant_value().unsigned_abs()).unwrap_or(i128::MAX);
    divisor = gcd(divisor, constant);
    for (symbol, coefficient) in offset.terms() {
        if matches!(symbol, Symbol::Index(_)) {
            let magnitude = i128::try_from(coefficient.unsigned_abs()).unwrap_or(i128::MAX);
            divisor = gcd(divisor, magnitude);
        }
    }
    divisor
}

fn gcd(mut left: i128, mut right: i128) -> i128 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left.abs().max(1)
}

pub fn natural_alignment(width: i128) -> i128 {
    if width <= 0 {
        return 1;
    }
    width.isolate_lowest_one().max(1)
}
