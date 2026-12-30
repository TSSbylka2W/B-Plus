use crate::ir::MirFunction;
use bpc_typecheck::Ty;

const BASE_VALUES: [u64; 16] = [
    0,
    1,
    2,
    3,
    7,
    8,
    15,
    16,
    31,
    64,
    0x7FFF_FFFF_FFFF_FFFF,
    0x8000_0000_0000_0000,
    u64::MAX,
    0x5555_5555_5555_5555,
    0xAAAA_AAAA_AAAA_AAAA,
    0x0123_4567_89AB_CDEF,
];
const RANDOM_SAMPLES: usize = 32;
const MAX_POOL: usize = 20;

fn param_ty(function: &MirFunction, index: usize) -> Ty {
    function
        .params
        .get(index)
        .and_then(|reg| function.vregs.get(reg.index()))
        .map_or(Ty::Any, |info| info.ty.clone())
}

fn normalize(ty: &Ty, value: u64) -> u64 {
    match ty {
        Ty::Bool => u64::from(value != 0),
        Ty::Int(kind) => crate::opt_const::truncate(value, *kind),
        _ => value,
    }
}

fn in_range(function: &MirFunction, index: usize, value: u64) -> bool {
    let Some((lo, hi)) = function.param_ranges.get(index).copied().flatten() else {
        return true;
    };
    if lo > hi {
        return false;
    }
    let signed = value.cast_signed();
    signed >= lo && signed <= hi
}

fn push_unique(pool: &mut Vec<u64>, function: &MirFunction, index: usize, value: u64) {
    if in_range(function, index, value) && !pool.contains(&value) {
        pool.push(value);
    }
}

fn candidates(function: &MirFunction, index: usize) -> Vec<u64> {
    let ty = param_ty(function, index);
    let mut pool = Vec::new();
    for base in BASE_VALUES {
        let value = normalize(&ty, base);
        push_unique(&mut pool, function, index, value);
    }
    if let Some((lo, hi)) = function.param_ranges.get(index).copied().flatten()
        && lo <= hi
    {
        let middle = lo.saturating_add((hi.saturating_sub(lo)) / 2);
        for raw in [lo, middle, hi] {
            let value = normalize(&ty, raw.cast_unsigned());
            push_unique(&mut pool, function, index, value);
        }
    }
    if pool.is_empty() {
        pool.push(normalize(&ty, 0));
    }
    pool.truncate(MAX_POOL);
    pool
}

fn random_samples(function: &MirFunction, index: usize) -> Vec<u64> {
    let ty = param_ty(function, index);
    let mut samples = Vec::new();
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let range = function.param_ranges.get(index).copied().flatten();
    for _ in 0..RANDOM_SAMPLES * 4 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let raw = match range {
            Some((lo, hi)) if lo <= hi => {
                let span = i128::from(hi) - i128::from(lo) + 1;
                let offset = i128::from(state) % span;
                i64::try_from(i128::from(lo) + offset.abs())
                    .map_or_else(|_| lo.cast_unsigned(), i64::cast_unsigned)
            }
            _ => state,
        };
        let value = normalize(&ty, raw);
        if in_range(function, index, value) {
            samples.push(value);
            if samples.len() >= RANDOM_SAMPLES {
                break;
            }
        }
    }
    samples
}

pub(super) fn corpus(function: &MirFunction) -> Vec<Vec<u64>> {
    let arity = function.params.len();
    if arity == 0 {
        return vec![Vec::new()];
    }
    if arity == 1 {
        let mut pool = candidates(function, 0);
        pool.extend(random_samples(function, 0));
        return pool.into_iter().map(|value| vec![value]).collect();
    }
    if arity != 2 {
        return Vec::new();
    }
    let left = candidates(function, 0);
    let right = candidates(function, 1);
    let mut samples = Vec::new();
    for &first in &left {
        for &second in &right {
            samples.push(vec![first, second]);
        }
    }
    samples
}
