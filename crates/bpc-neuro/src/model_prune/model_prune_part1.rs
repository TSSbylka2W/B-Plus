use super::{
    NeuroError, Result, StreamPruneStats, activation_value, count_nonzero, input_profile,
    output_profile, score_bits,
};
pub fn kth_threshold(
    weights: &[f32],
    rows: usize,
    cols: usize,
    input: &[f32],
    output: &[f32],
    keep_count: usize,
) -> (u32, usize) {
    let top_hist = score_bits(weights, rows, cols, input, output);
    let mut remaining = keep_count;
    let mut high_bucket = 0_u16;
    for bucket in (0..=u16::MAX).rev() {
        let count = top_hist.get(usize::from(bucket)).copied().unwrap_or(0);
        if remaining <= count {
            high_bucket = bucket;
            break;
        }
        remaining = remaining.saturating_sub(count);
    }
    let mut low_hist = vec![0_usize; 65_536];
    for row in 0..rows {
        let out = output.get(row).copied().unwrap_or(0.0);
        let base = row.saturating_mul(cols);
        for col in 0..cols {
            let Some(weight) = weights.get(base.saturating_add(col)).copied() else {
                continue;
            };
            if weight == 0.0 || !weight.is_finite() {
                continue;
            }
            let input_value = input.get(col).copied().unwrap_or(0.0);
            let score = weight.abs() * activation_value(input_value, out);
            if !(score > 0.0 && score.is_finite()) {
                continue;
            }
            let bits = score.to_bits();
            if bits >> 16 != u32::from(high_bucket) {
                continue;
            }
            let low = usize::try_from(bits & 0xffff).unwrap_or(0);
            if let Some(slot) = low_hist.get_mut(low) {
                *slot = slot.saturating_add(1);
            }
        }
    }
    let mut low_remaining = remaining;
    let mut low_bucket = 0_u16;
    for bucket in (0..=u16::MAX).rev() {
        let count = low_hist.get(usize::from(bucket)).copied().unwrap_or(0);
        if low_remaining <= count {
            low_bucket = bucket;
            break;
        }
        low_remaining = low_remaining.saturating_sub(count);
    }
    let threshold_bits = (u32::from(high_bucket) << 16) | u32::from(low_bucket);
    (threshold_bits, low_remaining)
}

pub fn apply_threshold(
    weights: &mut [f32],
    rows: usize,
    cols: usize,
    input: &[f32],
    output: &[f32],
    threshold_bits: u32,
    equal_budget: usize,
) -> usize {
    let mut equal_left = equal_budget;
    let mut kept = 0_usize;
    for row in 0..rows {
        let out = output.get(row).copied().unwrap_or(0.0);
        let base = row.saturating_mul(cols);
        for col in 0..cols {
            let index = base.saturating_add(col);
            let Some(weight) = weights.get_mut(index) else {
                continue;
            };
            let value = *weight;
            if value == 0.0 || !value.is_finite() {
                *weight = 0.0;
                continue;
            }
            let input_value = input.get(col).copied().unwrap_or(0.0);
            let score = value.abs() * activation_value(input_value, out);
            let bits = score.to_bits();
            let keep = if bits > threshold_bits {
                true
            } else if bits == threshold_bits && equal_left > 0 {
                equal_left = equal_left.saturating_sub(1);
                true
            } else {
                false
            };
            if keep {
                kept = kept.saturating_add(1);
            } else {
                *weight = 0.0;
            }
        }
    }
    kept
}

pub fn prune_f32_in_place(
    weights: &mut [f32],
    rows: usize,
    cols: usize,
    features: &[Vec<(usize, f32)>],
    keep_percent: u8,
    terminal_docs: usize,
) -> Result<StreamPruneStats> {
    if keep_percent == 0 || keep_percent > 100 {
        return Err(NeuroError::Model(
            "keep_percent must be between 1 and 100".to_owned(),
        ));
    }
    let total = rows
        .checked_mul(cols)
        .ok_or_else(|| NeuroError::Model("matrix dimensions overflow".to_owned()))?;
    if rows == 0 || cols == 0 || weights.len() != total {
        return Err(NeuroError::Model(
            "weight shape does not match matrix".to_owned(),
        ));
    }
    for value in weights.iter_mut() {
        if !value.is_finite() {
            *value = 0.0;
        }
    }
    let input = input_profile(features, cols);
    let output = output_profile(weights, rows, cols, features);
    let nonzero = count_nonzero(weights);
    let requested = total
        .saturating_mul(usize::from(keep_percent))
        .saturating_add(99)
        .div_euclid(100);
    let target = requested.min(nonzero);
    let (threshold_bits, kept) = if target == 0 {
        (0_u32, 0_usize)
    } else if target >= nonzero {
        (0_u32, nonzero)
    } else {
        let (bits, budget) = kth_threshold(weights, rows, cols, &input, &output, target);
        let kept = apply_threshold(weights, rows, cols, &input, &output, bits, budget);
        (bits, kept)
    };
    let threshold = if threshold_bits == 0 {
        0.0
    } else {
        f32::from_bits(threshold_bits)
    };
    Ok(StreamPruneStats {
        rows,
        cols,
        total_synapses: total,
        kept_synapses: kept,
        threshold,
        input_activation: input,
        output_activation: output,
        terminal_docs,
    })
}
