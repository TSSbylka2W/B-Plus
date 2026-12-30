use crate::calibration::{CalibrationSet, CalibrationSource};
use crate::{NeuroError, Result, usize_to_u64};
use std::collections::BTreeMap;
use std::thread;

pub const MAX_MODEL_FEATURES: usize = 64;
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Clone, Debug)]
pub struct StreamPruneStats {
    pub rows: usize,
    pub cols: usize,
    pub total_synapses: usize,
    pub kept_synapses: usize,
    pub threshold: f32,
    pub input_activation: Vec<f32>,
    pub output_activation: Vec<f32>,
    pub terminal_docs: usize,
}

impl StreamPruneStats {
    pub fn kept_percent(&self) -> usize {
        if self.total_synapses == 0 {
            return 0;
        }
        self.kept_synapses
            .saturating_mul(100)
            .div_euclid(self.total_synapses)
    }
}

fn hash_token(token: &str) -> u64 {
    token.bytes().fold(FNV_OFFSET, |hash, byte| {
        let folded = if byte.is_ascii_uppercase() {
            byte.wrapping_add(32)
        } else {
            byte
        };
        (hash ^ u64::from(folded)).wrapping_mul(FNV_PRIME)
    })
}

fn feature_bucket(hash: u64, cols: usize) -> usize {
    usize::try_from(hash.rem_euclid(usize_to_u64(cols))).unwrap_or(0)
}

fn doc_features(text: &str, cols: usize) -> Vec<(usize, f32)> {
    let mut counts: BTreeMap<usize, f32> = BTreeMap::new();
    for token in text
        .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .filter(|token| token.chars().count() >= 2)
    {
        let bucket = feature_bucket(hash_token(token), cols);
        *counts.entry(bucket).or_insert(0.0) += 1.0;
        for trigram in token.as_bytes().windows(3) {
            let piece = String::from_utf8_lossy(trigram);
            let bucket = feature_bucket(hash_token(&piece), cols);
            *counts.entry(bucket).or_insert(0.0) += 0.25;
        }
    }
    let mut features: Vec<(usize, f32)> = counts
        .into_iter()
        .map(|(bucket, count)| (bucket, count.sqrt()))
        .collect();
    features.sort_by(|left, right| right.1.total_cmp(&left.1));
    features.truncate(MAX_MODEL_FEATURES);
    features
}

pub fn calibration_features(
    calibration: &CalibrationSet,
    cols: usize,
    terminal_boost: u32,
) -> Result<Vec<Vec<(usize, f32)>>> {
    calibration.validate()?;
    if cols == 0 {
        return Err(NeuroError::Model("matrix cols must be positive".to_owned()));
    }
    if terminal_boost == 0 {
        return Err(NeuroError::Model(
            "terminal_boost must be positive".to_owned(),
        ));
    }
    let boost = f32::from(
        u16::try_from(terminal_boost)
            .map_err(|_| NeuroError::Model("terminal_boost must fit into u16".to_owned()))?,
    );
    Ok(calibration
        .docs
        .iter()
        .map(|doc| {
            let scale = if doc.source == CalibrationSource::Terminal {
                boost
            } else {
                1.0
            };
            doc_features(&doc.text, cols)
                .into_iter()
                .map(|(bucket, value)| (bucket, value * scale))
                .collect()
        })
        .collect())
}

pub fn compact_calibration_features(
    calibration: &CalibrationSet,
    cols: usize,
    terminal_boost: u32,
    max_docs: usize,
) -> Result<Vec<Vec<(usize, f32)>>> {
    if max_docs == 0 {
        return Err(NeuroError::Model("max_docs must be positive".to_owned()));
    }
    let all = calibration_features(calibration, cols, terminal_boost)?;
    let mut terminal = Vec::new();
    let mut others = Vec::new();
    for (doc, features) in calibration.docs.iter().zip(all) {
        let score: f32 = features.iter().map(|(_, value)| *value).sum();
        if doc.source == CalibrationSource::Terminal {
            terminal.push((score, features));
        } else {
            others.push((score, features));
        }
    }
    terminal.sort_by(|left, right| right.0.total_cmp(&left.0));
    others.sort_by(|left, right| right.0.total_cmp(&left.0));
    let mut selected: Vec<Vec<(usize, f32)>> = terminal
        .into_iter()
        .take(max_docs)
        .map(|(_, features)| features)
        .collect();
    let remaining = max_docs.saturating_sub(selected.len());
    selected.extend(
        others
            .into_iter()
            .take(remaining)
            .map(|(_, features)| features),
    );
    Ok(selected)
}

fn input_profile(features: &[Vec<(usize, f32)>], cols: usize) -> Vec<f32> {
    let mut input = vec![0.0_f32; cols];
    for doc in features {
        for &(bucket, value) in doc {
            if let Some(slot) = input.get_mut(bucket) {
                *slot += value;
            }
        }
    }
    input
}

fn compute_rows(
    weights: &[f32],
    rows: usize,
    cols: usize,
    features: &[Vec<(usize, f32)>],
) -> Vec<f32> {
    let mut profile = vec![0.0_f32; rows];
    for (row, slot) in profile.iter_mut().enumerate() {
        let start = row.saturating_mul(cols);
        let Some(line) = weights.get(start..start.saturating_add(cols)) else {
            continue;
        };
        let mut total = 0.0_f32;
        for doc in features {
            let mut dot = 0.0_f32;
            for &(bucket, value) in doc {
                if let Some(weight) = line.get(bucket) {
                    dot = weight.mul_add(value, dot);
                }
            }
            total += dot.abs();
        }
        *slot = total;
    }
    profile
}

fn output_profile(
    weights: &[f32],
    rows: usize,
    cols: usize,
    features: &[Vec<(usize, f32)>],
) -> Vec<f32> {
    let mut out = vec![0.0_f32; rows];
    if rows == 0 {
        return out;
    }
    let available = thread::available_parallelism().map_or(1, |value| value.get());
    let workers = if rows >= 64 {
        available.min(rows).max(1)
    } else {
        1
    };
    let chunk = rows.div_ceil(workers).max(1);
    if workers == 1 {
        return compute_rows(weights, rows, cols, features);
    }
    thread::scope(|scope| {
        let mut handles = Vec::new();
        let mut start = 0_usize;
        while start < rows {
            let end = start.saturating_add(chunk).min(rows);
            let begin = start.saturating_mul(cols);
            let finish = end.saturating_mul(cols);
            let Some(slice) = weights.get(begin..finish) else {
                break;
            };
            let count = end.saturating_sub(start);
            handles.push(scope.spawn(move || compute_rows(slice, count, cols, features)));
            start = end;
        }
        let mut cursor = 0_usize;
        for handle in handles {
            let part = handle.join().unwrap_or_default();
            let take = part.len().min(rows.saturating_sub(cursor));
            if let Some(dest) = out.get_mut(cursor..cursor.saturating_add(take)) {
                dest.copy_from_slice(&part[..take]);
            }
            cursor = cursor.saturating_add(take);
        }
    });
    out
}

fn activation_value(input: f32, output: f32) -> f32 {
    0.5_f32
        .mul_add(input, 0.5_f32 * output)
        .max(f32::MIN_POSITIVE)
}

fn score_bits(
    weights: &[f32],
    rows: usize,
    cols: usize,
    input: &[f32],
    output: &[f32],
) -> Vec<usize> {
    let mut hist = vec![0_usize; 65_536];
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
            if score > 0.0 && score.is_finite() {
                let bucket = usize::try_from(score.to_bits() >> 16).unwrap_or(0);
                if let Some(slot) = hist.get_mut(bucket) {
                    *slot = slot.saturating_add(1);
                }
            }
        }
    }
    hist
}

fn count_nonzero(weights: &[f32]) -> usize {
    weights
        .iter()
        .filter(|value| **value != 0.0 && value.is_finite())
        .count()
}
mod model_prune_part1;
pub use self::model_prune_part1::*;
