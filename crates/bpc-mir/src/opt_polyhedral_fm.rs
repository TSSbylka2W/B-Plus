use std::collections::BTreeSet;

const MAX_CONSTRAINTS: usize = 4000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Feasibility {
    Feasible,
    Infeasible,
    Unknown,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Linear {
    pub coeffs: Vec<i128>,
    pub rhs: i128,
}

impl Linear {
    pub fn new(coeffs: Vec<i128>, rhs: i128) -> Self {
        Self { coeffs, rhs }
    }
}

pub fn feasible(variable_count: usize, constraints: Vec<Linear>) -> Feasibility {
    if constraints
        .iter()
        .any(|constraint| constraint.coeffs.len() != variable_count)
    {
        return Feasibility::Unknown;
    }
    let mut current = match normalize(constraints) {
        Ok(list) => list,
        Err(status) => return status,
    };
    let mut active: Vec<usize> = (0..variable_count).collect();
    while !current.is_empty() {
        let Some(variable) = choose_variable(&active, &current) else {
            return Feasibility::Feasible;
        };
        active.retain(|candidate| *candidate != variable);
        current = match eliminate(&current, variable) {
            Ok(list) => list,
            Err(status) => return status,
        };
    }
    Feasibility::Feasible
}

fn choose_variable(active: &[usize], constraints: &[Linear]) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None;
    for &variable in active {
        let mut positive = 0_usize;
        let mut negative = 0_usize;
        let mut total = 0_usize;
        for constraint in constraints {
            let coefficient = constraint.coeffs.get(variable).copied().unwrap_or(0);
            if coefficient > 0 {
                positive = positive.saturating_add(1);
            } else if coefficient < 0 {
                negative = negative.saturating_add(1);
            }
            if coefficient != 0 {
                total = total.saturating_add(1);
            }
        }
        if total == 0 {
            continue;
        }
        let cost = positive.saturating_mul(negative);
        if best.is_none_or(|(best_cost, _)| cost < best_cost) {
            best = Some((cost, variable));
        }
    }
    best.map(|(_, variable)| variable)
}

fn eliminate(constraints: &[Linear], variable: usize) -> Result<Vec<Linear>, Feasibility> {
    let mut positive: Vec<&Linear> = Vec::new();
    let mut negative: Vec<&Linear> = Vec::new();
    let mut kept: Vec<Linear> = Vec::new();
    for constraint in constraints {
        let coefficient = constraint
            .coeffs
            .get(variable)
            .copied()
            .ok_or(Feasibility::Unknown)?;
        match coefficient.cmp(&0) {
            std::cmp::Ordering::Greater => positive.push(constraint),
            std::cmp::Ordering::Less => negative.push(constraint),
            std::cmp::Ordering::Equal => kept.push(constraint.clone()),
        }
    }
    let capacity = kept
        .len()
        .saturating_add(positive.len().saturating_mul(negative.len()));
    let mut generated: Vec<Linear> = Vec::with_capacity(capacity.min(MAX_CONSTRAINTS));
    generated.extend(kept);
    for left in &positive {
        let left_coefficient = left
            .coeffs
            .get(variable)
            .copied()
            .ok_or(Feasibility::Unknown)?;
        for right in &negative {
            let right_coefficient = right
                .coeffs
                .get(variable)
                .copied()
                .ok_or(Feasibility::Unknown)?;
            let left_factor = right_coefficient
                .checked_neg()
                .ok_or(Feasibility::Unknown)?;
            let combined = combine(left, left_factor, right, left_coefficient)?;
            generated.push(combined);
            if generated.len() > MAX_CONSTRAINTS {
                return Err(Feasibility::Unknown);
            }
        }
    }
    normalize(generated)
}

fn combine(
    left: &Linear,
    left_factor: i128,
    right: &Linear,
    right_factor: i128,
) -> Result<Linear, Feasibility> {
    let mut coeffs = Vec::with_capacity(left.coeffs.len());
    for (left_value, right_value) in left.coeffs.iter().zip(&right.coeffs) {
        let combined = left_value
            .checked_mul(left_factor)
            .and_then(|scaled| {
                right_value
                    .checked_mul(right_factor)
                    .and_then(|other| scaled.checked_add(other))
            })
            .ok_or(Feasibility::Unknown)?;
        coeffs.push(combined);
    }
    let rhs = left
        .rhs
        .checked_mul(left_factor)
        .and_then(|scaled| {
            right
                .rhs
                .checked_mul(right_factor)
                .and_then(|other| scaled.checked_add(other))
        })
        .ok_or(Feasibility::Unknown)?;
    Ok(Linear { coeffs, rhs })
}

fn normalize(constraints: Vec<Linear>) -> Result<Vec<Linear>, Feasibility> {
    let mut unique = BTreeSet::new();
    for mut constraint in constraints {
        let mut divisor = 0_i128;
        for coefficient in &constraint.coeffs {
            let magnitude = coefficient.checked_abs().ok_or(Feasibility::Unknown)?;
            divisor = greatest_common_divisor(divisor, magnitude);
        }
        if divisor == 0 {
            if constraint.rhs < 0 {
                return Err(Feasibility::Infeasible);
            }
            continue;
        }
        if divisor > 1 {
            for coefficient in &mut constraint.coeffs {
                *coefficient = coefficient
                    .checked_div(divisor)
                    .ok_or(Feasibility::Unknown)?;
            }
            constraint.rhs = constraint.rhs.div_euclid(divisor);
        }
        unique.insert(constraint);
    }
    Ok(unique.into_iter().collect())
}

fn greatest_common_divisor(mut left: i128, mut right: i128) -> i128 {
    while right != 0 {
        let remainder = left.checked_rem(right).unwrap_or(0);
        left = right;
        right = remainder;
    }
    left
}
