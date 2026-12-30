pub use crate::calibration::{
    CalibrationDoc, CalibrationSet, CalibrationSource, SourceCounts, TerminalCoverage,
    collect_workspace, terminal_calibration_docs,
};
use crate::{NeuroError, Result, usize_to_u64};
use std::collections::BTreeMap;
use std::path::Path;

pub const DEFAULT_KEEP_PERCENT: u8 = 25;
pub const DEFAULT_TERMINAL_BOOST: u32 = 8;
const MAX_FEATURES_PER_DOC: usize = 192;
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

pub const UNWANTED_LANGUAGE_MARKERS: &[&str] = &[
    "<?php",
    "<?=",
    "public class",
    "using System;",
    "<html",
    "<div",
    "SELECT ",
    "INSERT INTO",
    "console.log",
    "def __init__",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PruneConfig {
    pub keep_percent: u8,
    pub terminal_boost: u32,
}

impl Default for PruneConfig {
    fn default() -> Self {
        Self {
            keep_percent: DEFAULT_KEEP_PERCENT,
            terminal_boost: DEFAULT_TERMINAL_BOOST,
        }
    }
}

impl PruneConfig {
    fn validate(self) -> Result<Self> {
        if self.keep_percent == 0 || self.keep_percent > 100 {
            return Err(NeuroError::Model(
                "keep_percent must be between 1 and 100".to_owned(),
            ));
        }
        if self.terminal_boost == 0 {
            return Err(NeuroError::Model(
                "terminal_boost must be positive".to_owned(),
            ));
        }
        Ok(self)
    }
}

#[derive(Clone, Debug)]
pub struct PruneMask {
    pub rows: usize,
    pub cols: usize,
    pub kept_synapses: usize,
    pub total_synapses: usize,
    pub threshold: f64,
    pub keep: Vec<bool>,
    pub input_activation: Vec<f64>,
    pub output_activation: Vec<f64>,
    pub terminal_docs: usize,
}

impl PruneMask {
    pub fn kept_percent(&self) -> usize {
        if self.total_synapses == 0 {
            return 0;
        }
        self.kept_synapses.saturating_mul(100) / self.total_synapses
    }

    pub fn apply(&self, weights: &mut [f64]) -> Result<()> {
        if weights.len() != self.keep.len() {
            return Err(NeuroError::Model(
                "weight length does not match prune mask".to_owned(),
            ));
        }
        for (weight, &keep) in weights.iter_mut().zip(self.keep.iter()) {
            if !keep {
                *weight = 0.0;
            }
        }
        Ok(())
    }
}

pub fn workspace_calibration(root: &Path) -> Result<CalibrationSet> {
    let set = collect_workspace(root);
    set.validate()?;
    Ok(set)
}

pub fn is_unwanted_snippet(text: &str) -> bool {
    UNWANTED_LANGUAGE_MARKERS
        .iter()
        .any(|marker| text.contains(marker))
}

fn hash_token(token: &str) -> u64 {
    let mut hash = FNV_OFFSET;
    for byte in token.bytes() {
        let folded = if byte.is_ascii_uppercase() {
            byte + 32
        } else {
            byte
        };
        hash ^= u64::from(folded);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn feature_bucket(hash: u64, cols: usize) -> usize {
    usize::try_from(hash % usize_to_u64(cols)).unwrap_or(0)
}

fn doc_features(text: &str, cols: usize) -> Vec<(usize, f64)> {
    let mut counts: BTreeMap<usize, f64> = BTreeMap::new();
    for token in text
        .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .filter(|token| token.chars().count() >= 2)
    {
        let bucket = feature_bucket(hash_token(token), cols);
        *counts.entry(bucket).or_insert(0.0) += 1.0;
        for trigram in token.as_bytes().windows(3) {
            let value = String::from_utf8_lossy(trigram);
            let bucket = feature_bucket(hash_token(&value), cols);
            *counts.entry(bucket).or_insert(0.0) += 0.25;
        }
    }
    let mut features: Vec<(usize, f64)> = counts
        .into_iter()
        .map(|(bucket, count)| (bucket, count.sqrt()))
        .collect();
    features.sort_by(|left, right| right.1.total_cmp(&left.1));
    features.truncate(MAX_FEATURES_PER_DOC);
    features
}

fn weighted_features(
    calibration: &CalibrationSet,
    cols: usize,
    terminal_boost: u32,
) -> Vec<Vec<(usize, f64)>> {
    let boost = f64::from(terminal_boost);
    calibration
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
        .collect()
}

fn validate_shape(weights: &[f64], rows: usize, cols: usize) -> Result<usize> {
    let expected = rows
        .checked_mul(cols)
        .ok_or_else(|| NeuroError::Model("matrix dimensions overflow".to_owned()))?;
    if weights.len() != expected || rows == 0 || cols == 0 {
        return Err(NeuroError::Model(
            "weight shape does not match matrix".to_owned(),
        ));
    }
    Ok(expected)
}

pub fn activation_profile(
    weights: &[f64],
    rows: usize,
    cols: usize,
    calibration: &CalibrationSet,
    terminal_boost: u32,
) -> Result<(Vec<f64>, Vec<f64>)> {
    validate_shape(weights, rows, cols)?;
    calibration.validate()?;
    if terminal_boost == 0 {
        return Err(NeuroError::Model(
            "terminal_boost must be positive".to_owned(),
        ));
    }
    let features = weighted_features(calibration, cols, terminal_boost);
    let mut input_activation = vec![0.0_f64; cols];
    for doc in &features {
        for &(bucket, value) in doc {
            input_activation[bucket] += value;
        }
    }
    let mut output_activation = vec![0.0_f64; rows];
    for (row, slot) in output_activation.iter_mut().enumerate() {
        let base = row * cols;
        for doc in &features {
            let mut sum = 0.0_f64;
            for &(bucket, value) in doc {
                if let Some(weight) = weights.get(base + bucket) {
                    sum += weight * value;
                }
            }
            *slot += sum.abs();
        }
    }
    Ok((input_activation, output_activation))
}

pub fn prune_matrix(
    weights: &[f64],
    rows: usize,
    cols: usize,
    calibration: &CalibrationSet,
    config: PruneConfig,
) -> Result<PruneMask> {
    let config = config.validate()?;
    let total = validate_shape(weights, rows, cols)?;
    let (input_activation, output_activation) =
        activation_profile(weights, rows, cols, calibration, config.terminal_boost)?;
    let mut scored: Vec<(f64, usize)> = Vec::new();
    for (row, output) in output_activation.iter().enumerate() {
        let base = row * cols;
        for (col, input) in input_activation.iter().enumerate() {
            let weight = weights[base + col].abs();
            if weight == 0.0 {
                continue;
            }
            let activation = (0.5 * input + 0.5 * output).max(f64::MIN_POSITIVE);
            scored.push((weight * activation, base + col));
        }
    }
    scored.sort_by(|left, right| right.0.total_cmp(&left.0));
    let percent = usize::from(config.keep_percent);
    let requested = total
        .saturating_mul(percent)
        .saturating_add(99)
        .div_euclid(100);
    let keep_count = requested.min(scored.len());
    let threshold = if keep_count == 0 {
        f64::INFINITY
    } else {
        scored
            .get(keep_count - 1)
            .map_or(f64::INFINITY, |entry| entry.0)
    };
    let mut keep = vec![false; total];
    for &(_, index) in scored.iter().take(keep_count) {
        if let Some(slot) = keep.get_mut(index) {
            *slot = true;
        }
    }
    Ok(PruneMask {
        rows,
        cols,
        kept_synapses: keep_count,
        total_synapses: total,
        threshold,
        keep,
        input_activation,
        output_activation,
        terminal_docs: calibration
            .docs
            .iter()
            .filter(|doc| doc.source == CalibrationSource::Terminal)
            .count(),
    })
}
