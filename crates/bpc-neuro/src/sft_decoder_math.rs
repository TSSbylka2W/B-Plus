use rayon::prelude::*;

pub const RMS_EPS: f32 = 1.0e-5;
const CHUNK: usize = 16;

fn mix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

pub fn fill_uniform(values: &mut [f32], seed: u64, scale: f32) {
    let mut state = seed ^ 0xD1B5_4A32_D192_ED03;
    for slot in values.iter_mut() {
        state = mix64(state);
        let raw = f32::from(u16::try_from((state >> 40) & 0xffff).unwrap_or(0));
        let unit = raw / 32768.0 - 1.0;
        *slot = unit * scale;
    }
}

pub fn dot(left: &[f32], right: &[f32]) -> f32 {
    let mut sum = 0.0_f32;
    for (left_value, right_value) in left.iter().zip(right.iter()) {
        let product = *left_value * *right_value;
        sum += product;
    }
    sum
}

pub fn add_into(target: &mut [f32], source: &[f32]) {
    for (slot, value) in target.iter_mut().zip(source.iter()) {
        *slot += *value;
    }
}

fn linear_chunk(
    input: &[f32],
    rows: usize,
    in_dim: usize,
    weight: &[f32],
    out_dim: usize,
    start: usize,
    width: usize,
) -> Vec<f32> {
    let mut acc = vec![0.0_f32; rows * width];
    for i in 0..in_dim {
        let w_base = i * out_dim + start;
        let Some(segment) = weight.get(w_base..w_base + width) else {
            continue;
        };
        for p in 0..rows {
            let value = input[p * in_dim + i];
            if value == 0.0 {
                continue;
            }
            let row_acc = &mut acc[p * width..(p + 1) * width];
            for column in 0..width {
                let product = value * segment[column];
                row_acc[column] += product;
            }
        }
    }
    acc
}

pub fn linear_rows(
    input: &[f32],
    rows: usize,
    in_dim: usize,
    weight: &[f32],
    out_dim: usize,
) -> Vec<f32> {
    let mut out = vec![0.0_f32; rows.saturating_mul(out_dim)];
    if rows == 0 || in_dim == 0 || out_dim == 0 {
        return out;
    }
    let chunks = out_dim.div_ceil(CHUNK);
    let pieces: Vec<(usize, Vec<f32>)> = (0..chunks)
        .into_par_iter()
        .map(|chunk_index| {
            let start = chunk_index * CHUNK;
            let width = (out_dim - start).min(CHUNK);
            (
                start,
                linear_chunk(input, rows, in_dim, weight, out_dim, start, width),
            )
        })
        .collect();
    for (start, acc) in pieces {
        let width = acc.len() / rows.max(1);
        for p in 0..rows {
            let target = p * out_dim + start;
            if target + width <= out.len() {
                out[target..target + width]
                    .copy_from_slice(&acc[p * width..(p + 1) * width]);
            }
        }
    }
    out
}

pub fn linear_backward(
    dout: &[f32],
    dims: (usize, usize, usize),
    input: &[f32],
    weight: &[f32],
    dw: &mut [f32],
    din: &mut [f32],
) {
    let (rows, in_dim, out_dim) = dims;
    if rows == 0 || in_dim == 0 || out_dim == 0 {
        return;
    }
    let column_parts: Vec<Vec<f32>> = (0..in_dim)
        .into_par_iter()
        .map(|row_index| {
            let w_row = &weight[row_index * out_dim..(row_index + 1) * out_dim];
            let mut values = vec![0.0_f32; rows];
            for p in 0..rows {
                values[p] = dot(w_row, &dout[p * out_dim..(p + 1) * out_dim]);
            }
            values
        })
        .collect();
    for (row_index, values) in column_parts.into_iter().enumerate() {
        for p in 0..rows {
            din[p * in_dim + row_index] = values[p];
        }
    }
    dw.par_chunks_mut(out_dim)
        .enumerate()
        .for_each(|(i, grad_row)| {
            for p in 0..rows {
                let value = input[p * in_dim + i];
                if value == 0.0 {
                    continue;
                }
                let d_row = &dout[p * out_dim..(p + 1) * out_dim];
                for (slot, delta) in grad_row.iter_mut().zip(d_row.iter()) {
                    let product = value * *delta;
                    *slot += product;
                }
            }
        });
}

pub fn rmsnorm_rows(
    input: &[f32],
    rows: usize,
    dim: usize,
    gain: &[f32],
) -> (Vec<f32>, Vec<f32>) {
    let mut out = vec![0.0_f32; rows.saturating_mul(dim)];
    let mut inv = vec![0.0_f32; rows];
    if rows == 0 || dim == 0 {
        return (out, inv);
    }
    let width = f32::from(u16::try_from(dim.min(usize::from(u16::MAX))).unwrap_or(1));
    out.par_chunks_mut(dim)
        .zip(inv.par_iter_mut())
        .zip(input.par_chunks(dim))
        .for_each(|((out_row, inv_slot), in_row)| {
            let mean = dot(in_row, in_row) / width;
            let scale = 1.0 / (mean + RMS_EPS).sqrt();
            *inv_slot = scale;
            for i in 0..dim {
                let g = gain.get(i).copied().unwrap_or(1.0);
                out_row[i] = in_row[i] * scale * g;
            }
        });
    (out, inv)
}

pub fn rmsnorm_backward(
    dy: &[f32],
    dims: (usize, usize),
    input: &[f32],
    inv: &[f32],
    gain: &[f32],
    dgain: &mut [f32],
    dx: &mut [f32],
) {
    let (rows, dim) = dims;
    if rows == 0 || dim == 0 {
        return;
    }
    let width = f32::from(u16::try_from(dim.min(usize::from(u16::MAX))).unwrap_or(1));
    for p in 0..rows {
        let in_row = &input[p * dim..(p + 1) * dim];
        let grad_row = &dy[p * dim..(p + 1) * dim];
        let target_row = &mut dx[p * dim..(p + 1) * dim];
        let scale = inv[p];
        let mut dot_terms = 0.0_f32;
        for i in 0..dim {
            let gain_value = gain.get(i).copied().unwrap_or(1.0);
            let term = grad_row[i] * in_row[i] * scale;
            dgain[i] += term;
            let weighted = grad_row[i] * gain_value * in_row[i];
            dot_terms += weighted;
        }
        let coeff = dot_terms * scale * scale / width;
        for i in 0..dim {
            let gain_value = gain.get(i).copied().unwrap_or(1.0);
            let gain_part = grad_row[i] * gain_value;
            let coeff_part = coeff * in_row[i];
            let inner = gain_part - coeff_part;
            let contribution = scale * inner;
            target_row[i] += contribution;
        }
    }
}

pub fn softmax_in_place(values: &mut [f32]) {
    let mut best = f32::NEG_INFINITY;
    for value in values.iter() {
        if value.is_finite() && *value > best {
            best = *value;
        }
    }
    if !best.is_finite() {
        values.fill(0.0);
        return;
    }
    let mut total = 0.0_f32;
    for value in values.iter_mut() {
        let exp = (*value - best).exp();
        *value = exp;
        total += exp;
    }
    if total > 0.0 && total.is_finite() {
        let inv = 1.0 / total;
        for value in values.iter_mut() {
            *value *= inv;
        }
    }
}
