use bpc_parser::ast::{Param, TypeExpr};
use bpc_services::FixedRng;

pub fn bounds(params: &[Param]) -> Result<Vec<(i64, i64)>, String> {
    params
        .iter()
        .map(|param| bounds_for(&param.ty, &param.name))
        .collect()
}

fn bounds_for(ty: &TypeExpr, name: &str) -> Result<(i64, i64), String> {
    let TypeExpr::Range { lo, hi, .. } = ty else {
        return Err(format!(
            "property parameter `{name}` needs a static range such as `i64[0..16]`"
        ));
    };
    let lo = lo.as_const();
    let hi = hi.as_const();
    let (Some(lo), Some(hi)) = (lo, hi) else {
        return Err(format!(
            "property parameter `{name}` needs constant static range bounds"
        ));
    };
    let lo =
        i64::try_from(lo).map_err(|_| format!("range lower bound of `{name}` overflows i64"))?;
    let hi =
        i64::try_from(hi).map_err(|_| format!("range upper bound of `{name}` overflows i64"))?;
    if lo > hi {
        return Err(format!("property parameter `{name}` has an empty range"));
    }
    Ok((lo, hi))
}

pub fn generate(rng: &mut FixedRng, bounds: &[(i64, i64)], trial: usize) -> Vec<i64> {
    bounds
        .iter()
        .map(|&(lo, hi)| boundary_or_random(rng, lo, hi, trial))
        .collect()
}

fn boundary_or_random(rng: &mut FixedRng, lo: i64, hi: i64, trial: usize) -> i64 {
    let mid = lo.saturating_add(hi.saturating_sub(lo) / 2);
    match trial {
        0 => lo,
        1 => hi,
        2 => mid,
        3 => lo.saturating_add(1).min(hi),
        4 => hi.saturating_sub(1).max(lo),
        _ => {
            let width = i128::from(hi) - i128::from(lo) + 1;
            if width <= 0 {
                return lo;
            }
            let offset = u128::from(rng.next_u64()) % u128::try_from(width).unwrap_or(1);
            let value = i128::from(lo) + i128::try_from(offset).unwrap_or(0);
            i64::try_from(value).unwrap_or(lo)
        }
    }
}

pub fn shrink<F>(bounds: &[(i64, i64)], values: Vec<i64>, mut fails: F) -> Vec<i64>
where
    F: FnMut(&[i64]) -> bool,
{
    let mut current = values;
    for (index, &(lo, hi)) in bounds.iter().enumerate() {
        let Some(&value) = current.get(index) else {
            continue;
        };
        if value <= lo {
            continue;
        }
        let mut best = value;
        let candidate = lo;
        current[index] = candidate;
        if fails(&current) {
            best = candidate;
        } else {
            let mut low = lo;
            let mut high = value;
            for _ in 0..24 {
                if low >= high {
                    break;
                }
                let mid = low + (high - low) / 2;
                current[index] = mid;
                if fails(&current) {
                    best = mid;
                    high = mid;
                } else {
                    low = mid.saturating_add(1);
                }
            }
        }
        current[index] = best.min(hi).max(lo);
    }
    current
}

pub fn describe(params: &[Param], values: &[i64]) -> String {
    params
        .iter()
        .zip(values.iter())
        .map(|(param, value)| format!("{} = {value}", param.name))
        .collect::<Vec<_>>()
        .join(", ")
}
