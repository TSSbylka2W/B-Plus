use crate::braid::{BraidMatrix, braid_word};
use crate::sparse_tile::{
    DEFAULT_TILE_KEEP_PERCENT, SparseTernaryMatrix, SparseTileMask, TILE_WEIGHTS,
};
use crate::spike7d::{PLANE_BITS, SpikeState7D};
use crate::ternary::quantize_one;
use crate::tropical::Tropical;
use crate::{NeuroError, Result};

pub const DEFAULT_MAGNITUDE_THRESHOLD: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransplantConfig {
    pub magnitude_threshold: f32,
    pub tile_keep_percent: u8,
}

impl Default for TransplantConfig {
    fn default() -> Self {
        Self {
            magnitude_threshold: DEFAULT_MAGNITUDE_THRESHOLD,
            tile_keep_percent: DEFAULT_TILE_KEEP_PERCENT,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransplantedMatrix {
    pub name: String,
    pub rows: usize,
    pub cols: usize,
    pub matrix: SparseTernaryMatrix,
    pub spikes: SpikeState7D,
    pub braid: BraidMatrix,
    pub tropical: Vec<Tropical>,
}

fn validate_input(rows: usize, cols: usize, len: usize) -> Result<()> {
    let expected = rows
        .checked_mul(cols)
        .ok_or_else(|| NeuroError::Model("matrix dimensions overflow".to_owned()))?;
    if rows == 0 || cols == 0 || len != expected {
        return Err(NeuroError::Model(
            "matrix shape does not match weights".to_owned(),
        ));
    }
    Ok(())
}

fn spike_binding(cols: usize, trits: &[i8], tiles: &SparseTileMask) -> SpikeState7D {
    let mut state = SpikeState7D::empty();
    for (index, &trit) in trits.iter().enumerate() {
        if trit == 0 || !tiles.is_active(index / TILE_WEIGHTS) {
            continue;
        }
        let row = index / cols;
        let col = index % cols;
        let sign = match trit {
            -1 => 0_usize,
            1 => 2_usize,
            _ => 1_usize,
        };
        let row_mix = (row.wrapping_mul(131).wrapping_add(col)) % PLANE_BITS;
        let col_mix = (col.wrapping_mul(67).wrapping_add(row)) % PLANE_BITS;
        let sign_mix = (index.wrapping_mul(31).wrapping_add(sign)) % PLANE_BITS;
        state.insert(0, row % PLANE_BITS);
        state.insert(1, col % PLANE_BITS);
        state.insert(2, row_mix);
        state.insert(3, col_mix);
        state.insert(4, index % PLANE_BITS);
        state.insert(5, (index / TILE_WEIGHTS) % PLANE_BITS);
        state.insert(6, sign_mix);
    }
    state
}

fn braid_binding(cols: usize, trits: &[i8]) -> BraidMatrix {
    let mut operations = Vec::new();
    for (index, &trit) in trits.iter().enumerate() {
        if trit == 0 {
            continue;
        }
        let row = index / cols;
        let magnitude = if row.is_multiple_of(2) { 1 } else { 2 };
        operations.push(trit * magnitude);
        if operations.len() >= 32 {
            break;
        }
    }
    braid_word(&operations).unwrap_or_else(BraidMatrix::identity)
}

fn tropical_binding(cols: usize, trits: &[i8]) -> Vec<Tropical> {
    let rows = trits.len().checked_div(cols).unwrap_or(0);
    let mut profile = Vec::with_capacity(rows);
    for row in 0..rows {
        let mut best = Tropical::zero();
        for col in 0..cols {
            if let Some(&trit) = trits.get(row * cols + col)
                && trit != 0
            {
                let weight = Tropical::new(i64::from(trit) * 1024);
                let score = Tropical::new(i64::try_from(col).unwrap_or(i64::MAX));
                best = best.join(weight.times(score));
            }
        }
        profile.push(best);
    }
    profile
}

impl TransplantedMatrix {
    pub fn from_f32(
        name: &str,
        rows: usize,
        cols: usize,
        weights: &[f32],
        config: TransplantConfig,
    ) -> Result<Self> {
        validate_input(rows, cols, weights.len())?;
        let trits: Vec<i8> = weights
            .iter()
            .map(|value| quantize_one(*value, config.magnitude_threshold))
            .collect();
        let tiles = SparseTileMask::from_weights(weights, config.tile_keep_percent)?;
        let mut gated = trits;
        for (index, value) in gated.iter_mut().enumerate() {
            if !tiles.is_active(index / TILE_WEIGHTS) {
                *value = 0;
            }
        }
        let spikes = spike_binding(cols, &gated, &tiles);
        let braid = braid_binding(cols, &gated);
        let tropical = tropical_binding(cols, &gated);
        let matrix = SparseTernaryMatrix::from_trits(rows, cols, &gated, tiles)?;
        Ok(Self {
            name: name.to_owned(),
            rows,
            cols,
            matrix,
            spikes,
            braid,
            tropical,
        })
    }

    pub fn from_bf16(
        name: &str,
        rows: usize,
        cols: usize,
        bits: &[u16],
        config: TransplantConfig,
    ) -> Result<Self> {
        let weights: Vec<f32> = bits
            .iter()
            .map(|value| f32::from_bits(u32::from(*value) << 16))
            .collect();
        Self::from_f32(name, rows, cols, &weights, config)
    }

    pub fn resonance(&self, other: &Self) -> u32 {
        self.spikes.popcount_resonance(&other.spikes)
    }
}
