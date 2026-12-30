pub use crate::polyhedral_tile::{
    MACRO_TILE, MICRO_TILE, REGISTER_INNER, REGISTER_OUTER, SpikeDomain, TileWindow, VECTOR_LANES,
    tile_windows,
};

pub const MAX_DIMS: usize = 4;
const MAX_POINTS: usize = 4096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AffineForm {
    pub constant: i64,
    pub coeffs: [i64; MAX_DIMS],
}

impl AffineForm {
    pub fn constant(value: i64) -> Self {
        Self {
            constant: value,
            coeffs: [0_i64; MAX_DIMS],
        }
    }

    pub fn index(level: usize) -> Self {
        let mut coeffs = [0_i64; MAX_DIMS];
        if let Some(slot) = coeffs.get_mut(level) {
            *slot = 1;
        }
        Self {
            constant: 0,
            coeffs,
        }
    }

    fn combine(self, other: Self, factor: i64) -> Option<Self> {
        let constant = self
            .constant
            .checked_add(other.constant.checked_mul(factor)?)?;
        let mut coeffs = [0_i64; MAX_DIMS];
        for (slot, (left, right)) in coeffs
            .iter_mut()
            .zip(self.coeffs.iter().zip(other.coeffs.iter()))
        {
            *slot = left.checked_add(right.checked_mul(factor)?)?;
        }
        Some(Self { constant, coeffs })
    }

    pub fn plus(self, other: Self) -> Option<Self> {
        self.combine(other, 1)
    }

    pub fn minus(self, other: Self) -> Option<Self> {
        self.combine(other, -1)
    }

    pub fn scale(self, factor: i64) -> Option<Self> {
        let constant = self.constant.checked_mul(factor)?;
        let mut coeffs = [0_i64; MAX_DIMS];
        for (slot, value) in coeffs.iter_mut().zip(self.coeffs.iter()) {
            *slot = value.checked_mul(factor)?;
        }
        Some(Self { constant, coeffs })
    }

    pub fn eval(&self, point: &[i64]) -> Option<i64> {
        let mut total = self.constant;
        for (index, coefficient) in self.coeffs.iter().enumerate() {
            if *coefficient == 0 {
                continue;
            }
            let value = *point.get(index)?;
            total = total.checked_add(coefficient.checked_mul(value)?)?;
        }
        Some(total)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FormRange {
    pub min: i64,
    pub max: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Bounds {
    pub dims: usize,
    pub low: [i64; MAX_DIMS],
    pub high: [i64; MAX_DIMS],
}

impl Bounds {
    pub fn from_sizes(sizes: &[usize]) -> Self {
        let mut low = [0_i64; MAX_DIMS];
        let mut high = [-1_i64; MAX_DIMS];
        let dims = sizes.len().min(MAX_DIMS);
        for (dim, size) in sizes.iter().take(MAX_DIMS).enumerate() {
            low[dim] = 0;
            high[dim] = i64::try_from(*size).unwrap_or(i64::MAX).saturating_sub(1);
        }
        Self { dims, low, high }
    }

    pub fn from_len(len: usize) -> Self {
        Self::from_sizes(&[len])
    }

    pub fn from_range(low: &[i64], high: &[i64]) -> Self {
        let dims = low.len().min(high.len()).min(MAX_DIMS);
        let mut low_out = [0_i64; MAX_DIMS];
        let mut high_out = [-1_i64; MAX_DIMS];
        low_out[..dims].copy_from_slice(&low[..dims]);
        high_out[..dims].copy_from_slice(&high[..dims]);
        Self {
            dims,
            low: low_out,
            high: high_out,
        }
    }

    pub fn contains(&self, point: &[i64]) -> bool {
        for dim in 0..self.dims {
            let Some(&value) = point.get(dim) else {
                return false;
            };
            if value < self.low[dim] || value > self.high[dim] {
                return false;
            }
        }
        true
    }

    fn is_empty(&self) -> bool {
        (0..self.dims).any(|dim| self.low[dim] > self.high[dim])
    }

    pub fn point_count(&self) -> Option<usize> {
        if self.is_empty() {
            return Some(0);
        }
        let mut count = 1_usize;
        for dim in 0..self.dims {
            let span = self.high[dim].checked_sub(self.low[dim])?.checked_add(1)?;
            count = count.checked_mul(usize::try_from(span).ok()?)?;
        }
        Some(count)
    }

    pub fn points(&self, limit: usize) -> Vec<[i64; MAX_DIMS]> {
        let mut out = Vec::new();
        if limit == 0 || self.dims == 0 || self.dims > MAX_DIMS || self.is_empty() {
            return out;
        }
        let mut point = self.low;
        loop {
            out.push(point);
            if out.len() >= limit {
                return out;
            }
            let mut dim = 0;
            loop {
                if dim >= self.dims {
                    return out;
                }
                let Some(next) = point[dim].checked_add(1) else {
                    return out;
                };
                if next <= self.high[dim] {
                    point[dim] = next;
                    break;
                }
                point[dim] = self.low[dim];
                dim += 1;
            }
        }
    }

    pub fn form_range(&self, form: &AffineForm) -> Option<FormRange> {
        let mut min = form.constant;
        let mut max = form.constant;
        for dim in 0..MAX_DIMS {
            let coefficient = form.coeffs[dim];
            if coefficient == 0 {
                continue;
            }
            if dim >= self.dims || self.is_empty() {
                return None;
            }
            let first = coefficient.checked_mul(self.low[dim])?;
            let second = coefficient.checked_mul(self.high[dim])?;
            min = min.checked_add(first.min(second))?;
            max = max.checked_add(first.max(second))?;
        }
        Some(FormRange { min, max })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Constraint {
    pub form: AffineForm,
    pub bound: i64,
}

impl Constraint {
    pub fn new(form: AffineForm, bound: i64) -> Self {
        Self { form, bound }
    }

    pub fn satisfied(&self, point: &[i64]) -> bool {
        self.form
            .eval(point)
            .is_some_and(|value| value <= self.bound)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProgramSolution {
    pub point: [i64; MAX_DIMS],
    pub value: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntegerProgram {
    pub bounds: Bounds,
    pub constraints: Vec<Constraint>,
    pub objective: AffineForm,
    pub maximize: bool,
}

impl IntegerProgram {
    pub fn feasible_points(&self, limit: usize) -> Vec<[i64; MAX_DIMS]> {
        let mut out = Vec::new();
        for point in self.bounds.points(limit) {
            if out.len() >= limit {
                break;
            }
            if self.constraints.iter().all(|item| item.satisfied(&point)) {
                out.push(point);
            }
        }
        out
    }

    pub fn solve(&self) -> Option<ProgramSolution> {
        let mut best: Option<ProgramSolution> = None;
        for point in self.feasible_points(MAX_POINTS) {
            let Some(value) = self.objective.eval(&point) else {
                continue;
            };
            let better = best.is_none_or(|current| {
                if self.maximize {
                    value > current.value
                } else {
                    value < current.value
                }
            });
            if better {
                best = Some(ProgramSolution { point, value });
            }
        }
        best
    }
}

pub fn residue_mod(form: &AffineForm, align: i64) -> Option<i64> {
    if align <= 0 {
        return None;
    }
    if form.coeffs.iter().any(|value| value % align != 0) {
        return None;
    }
    Some(form.constant.rem_euclid(align))
}

pub fn lattice_aligned(form: &AffineForm, align: i64) -> bool {
    residue_mod(form, align) == Some(0)
}

#[cfg(test)]
#[path = "polyhedral_tests.rs"]
mod tests;
