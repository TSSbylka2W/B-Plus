use super::Access;
use crate::gpu_affine::{Affine, GLOBAL_ID};

pub(super) fn conflicts(
    function: &crate::ir::MirFunction,
    accesses: &[Access],
    active: &[u32],
) -> Vec<String> {
    let mut messages = Vec::new();
    for first in 0..accesses.len() {
        for second in first..accesses.len() {
            let left = &accesses[first];
            let right = &accesses[second];
            if !left.write && !right.write {
                continue;
            }
            if left.atomic && right.atomic {
                continue;
            }
            if left.epochs.is_empty() || right.epochs.is_empty() {
                continue;
            }
            if first != second && left.epochs.is_disjoint(&right.epochs) {
                continue;
            }
            if !may_alias(left, right, active) {
                continue;
            }
            let kind = if first == second || (left.write && right.write) {
                "write-write"
            } else {
                "read-write"
            };
            let message = format!(
                "GPU shared-memory race in `{}`: {} conflict between blocks {} and {}",
                function.name, kind, left.block, right.block
            );
            if !messages.contains(&message) {
                messages.push(message);
            }
        }
    }
    messages
}

fn may_alias(left: &Access, right: &Access, active: &[u32]) -> bool {
    let (Some(first), Some(second)) = (&left.affine, &right.affine) else {
        return true;
    };
    if !base_compatible(first, second) {
        return true;
    }
    let keys = thread_keys(first, second);
    if keys.is_empty() {
        return ranges_overlap(first.constant, left.width, second.constant, right.width);
    }
    let independent = active.iter().any(|key| !keys.contains(key));
    let Some(samples) = samples(&keys) else {
        return true;
    };
    for (index1, values1) in samples.iter().enumerate() {
        for (index2, values2) in samples.iter().enumerate() {
            if index1 == index2 && !independent {
                continue;
            }
            let Some(offset1) = offset(first, &keys, values1) else {
                return true;
            };
            let Some(offset2) = offset(second, &keys, values2) else {
                return true;
            };
            if ranges_overlap(offset1, left.width, offset2, right.width) {
                return true;
            }
        }
    }
    false
}

fn base_compatible(first: &Affine, second: &Affine) -> bool {
    for (key, value) in &first.terms {
        if *key > GLOBAL_ID && second.terms.get(key) != Some(value) {
            return false;
        }
    }
    for (key, value) in &second.terms {
        if *key > GLOBAL_ID && first.terms.get(key) != Some(value) {
            return false;
        }
    }
    true
}

fn thread_keys(first: &Affine, second: &Affine) -> Vec<u32> {
    let mut keys = Vec::new();
    for key in 0..=GLOBAL_ID {
        let left = first.terms.get(&key).copied().unwrap_or(0);
        let right = second.terms.get(&key).copied().unwrap_or(0);
        if left != 0 || right != 0 {
            keys.push(key);
        }
    }
    keys
}

fn samples(keys: &[u32]) -> Option<Vec<Vec<i64>>> {
    let mut rows = vec![Vec::new()];
    for key in keys {
        let limit = if *key == GLOBAL_ID { 8 } else { 4 };
        let mut next = Vec::new();
        for row in &rows {
            for value in 0..limit {
                let mut sample = row.clone();
                sample.push(value);
                next.push(sample);
            }
        }
        if next.len() > 64 {
            return None;
        }
        rows = next;
    }
    Some(rows)
}

fn offset(affine: &Affine, keys: &[u32], values: &[i64]) -> Option<i64> {
    let mut total = affine.constant;
    for (key, value) in keys.iter().zip(values) {
        let coefficient = affine.terms.get(key).copied().unwrap_or(0);
        total = total.checked_add(coefficient.checked_mul(*value)?)?;
    }
    Some(total)
}

fn ranges_overlap(first: i64, first_width: u64, second: i64, second_width: u64) -> bool {
    let Ok(first_width) = i64::try_from(first_width) else {
        return true;
    };
    let Ok(second_width) = i64::try_from(second_width) else {
        return true;
    };
    let Some(first_end) = first.checked_add(first_width) else {
        return true;
    };
    let Some(second_end) = second.checked_add(second_width) else {
        return true;
    };
    first < second_end && second < first_end
}
