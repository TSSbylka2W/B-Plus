pub const CACHE_LINE_BYTES: usize = 64;
pub const TILE_LANES: usize = 8;

pub fn tiled_pair_sum(matrix: &[i64], rows: usize, cols: usize, tile: usize) -> Vec<i64> {
    let mut out = vec![0_i64; rows.saturating_mul(cols)];
    let tile = tile.max(1);
    for row_start in (0..rows).step_by(tile) {
        for col_start in (0..cols).step_by(tile) {
            let row_end = (row_start + tile).min(rows);
            let col_end = (col_start + tile).min(cols);
            for row in row_start..row_end {
                for col in col_start..col_end {
                    let index = row.saturating_mul(cols).saturating_add(col);
                    if let Some(slot) = out.get_mut(index) {
                        *slot = *slot + 1;
                    }
                }
            }
        }
    }
    out
}

pub fn affine_schedule(row: usize, col: usize, skew: usize) -> (usize, usize) {
    (row.saturating_add(col.saturating_mul(skew)), col)
}

pub fn line_aligned_offset(index: usize) -> usize {
    index & !(CACHE_LINE_BYTES - 1)
}

pub fn regular_loop_trip_count(low: usize, high: usize, step: usize) -> usize {
    if step == 0 || low >= high {
        return 0;
    }
    high.saturating_sub(low).div_ceil(step)
}

pub fn monoid_lane_count(elements: usize) -> usize {
    elements.div_ceil(TILE_LANES)
}
