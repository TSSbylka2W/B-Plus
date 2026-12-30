use crate::spike7d::BitPlane256;
use crate::ternary::PackedTernary;
use crate::{NeuroError, Result};

pub const TILE_WEIGHTS: usize = 256;
pub const DEFAULT_TILE_KEEP_PERCENT: u8 = 25;
const PLANE_TILES: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SparseTileMask {
    pub total_weights: usize,
    pub total_tiles: usize,
    planes: Vec<BitPlane256>,
}

impl SparseTileMask {
    pub fn empty(total_weights: usize) -> Self {
        let total_tiles = total_weights.div_ceil(TILE_WEIGHTS);
        let plane_count = total_tiles.div_ceil(PLANE_TILES);
        Self {
            total_weights,
            total_tiles,
            planes: vec![BitPlane256::empty(); plane_count],
        }
    }

    pub fn activate(&mut self, tile: usize) {
        if tile >= self.total_tiles {
            return;
        }
        let plane = tile / PLANE_TILES;
        let bit = tile % PLANE_TILES;
        if let Some(slot) = self.planes.get_mut(plane) {
            slot.insert(bit);
        }
    }

    pub fn is_active(&self, tile: usize) -> bool {
        if tile >= self.total_tiles {
            return false;
        }
        self.planes
            .get(tile / PLANE_TILES)
            .is_some_and(|plane| plane.contains(tile % PLANE_TILES))
    }

    pub fn active_tiles(&self) -> usize {
        self.planes.iter().map(|plane| plane.count()).sum()
    }

    pub fn active_weights(&self) -> usize {
        let mut weights = 0_usize;
        for tile in 0..self.total_tiles {
            if self.is_active(tile) {
                let start = tile.saturating_mul(TILE_WEIGHTS);
                weights += TILE_WEIGHTS.min(self.total_weights.saturating_sub(start));
            }
        }
        weights
    }

    pub fn plane_bytes(&self) -> usize {
        self.planes.len() * 32
    }

    pub fn planes(&self) -> &[BitPlane256] {
        &self.planes
    }

    pub fn from_planes(total_weights: usize, planes: Vec<BitPlane256>) -> Self {
        let total_tiles = total_weights.div_ceil(TILE_WEIGHTS);
        Self {
            total_weights,
            total_tiles,
            planes,
        }
    }

    pub fn from_magnitudes(magnitudes: &[f32], keep_percent: u8) -> Result<Self> {
        Self::from_weights(magnitudes, keep_percent)
    }

    pub fn from_weights(weights: &[f32], keep_percent: u8) -> Result<Self> {
        if keep_percent == 0 || keep_percent > 100 {
            return Err(NeuroError::Model(
                "tile keep_percent must be between 1 and 100".to_owned(),
            ));
        }
        let mut mask = Self::empty(weights.len());
        if mask.total_tiles == 0 {
            return Ok(mask);
        }
        let mut scored: Vec<(f64, usize)> = Vec::with_capacity(mask.total_tiles);
        for tile in 0..mask.total_tiles {
            let start = tile.saturating_mul(TILE_WEIGHTS);
            let end = (start + TILE_WEIGHTS).min(weights.len());
            let mut energy = 0.0_f64;
            for &value in &weights[start..end] {
                if value.is_finite() {
                    energy += f64::from(value.abs());
                }
            }
            scored.push((energy, tile));
        }
        scored.sort_by(|left, right| right.0.total_cmp(&left.0));
        let percent = usize::from(keep_percent);
        let keep_count = mask
            .total_tiles
            .saturating_mul(percent)
            .saturating_add(99)
            .div_euclid(100)
            .max(1)
            .min(mask.total_tiles);
        for &(_, tile) in scored.iter().take(keep_count) {
            mask.activate(tile);
        }
        Ok(mask)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveTile {
    pub tile: usize,
    pub packed: PackedTernary,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SparseTernaryMatrix {
    pub rows: usize,
    pub cols: usize,
    pub tiles: SparseTileMask,
    pub active: Vec<ActiveTile>,
    pub stored_bytes: usize,
}

impl SparseTernaryMatrix {
    pub fn from_trits(
        rows: usize,
        cols: usize,
        trits: &[i8],
        tiles: SparseTileMask,
    ) -> Result<Self> {
        let expected = rows
            .checked_mul(cols)
            .ok_or_else(|| NeuroError::Model("matrix dimensions overflow".to_owned()))?;
        if rows == 0 || cols == 0 || trits.len() != expected {
            return Err(NeuroError::Model(
                "trit buffer shape does not match matrix".to_owned(),
            ));
        }
        if tiles.total_weights != expected {
            return Err(NeuroError::Model(
                "sparse tile mask shape does not match matrix".to_owned(),
            ));
        }
        let mut active = Vec::new();
        let mut stored_bytes = tiles.plane_bytes();
        for tile in 0..tiles.total_tiles {
            if !tiles.is_active(tile) {
                continue;
            }
            let start = tile.saturating_mul(TILE_WEIGHTS);
            let end = (start + TILE_WEIGHTS).min(trits.len());
            let packed = PackedTernary::from_trits(&trits[start..end])?;
            stored_bytes = stored_bytes.saturating_add(packed.bytes.len());
            active.push(ActiveTile { tile, packed });
        }
        Ok(Self {
            rows,
            cols,
            tiles,
            active,
            stored_bytes,
        })
    }

    pub fn get(&self, index: usize) -> i8 {
        let tile = index / TILE_WEIGHTS;
        let start = tile.saturating_mul(TILE_WEIGHTS);
        let Ok(position) = self.active.binary_search_by_key(&tile, |entry| entry.tile) else {
            return 0;
        };
        let Some(entry) = self.active.get(position) else {
            return 0;
        };
        entry.packed.get(index - start)
    }

    pub fn nonzero_weights(&self) -> usize {
        self.active
            .iter()
            .map(|entry| {
                let mut count = 0_usize;
                let mut index = 0_usize;
                while index < entry.packed.len {
                    if entry.packed.get(index) != 0 {
                        count += 1;
                    }
                    index += 1;
                }
                count
            })
            .sum()
    }

    pub fn storage_percent_of_f32(&self) -> usize {
        let dense = self.rows.saturating_mul(self.cols).saturating_mul(4);
        if dense == 0 {
            return 0;
        }
        self.stored_bytes.saturating_mul(100) / dense
    }
}
