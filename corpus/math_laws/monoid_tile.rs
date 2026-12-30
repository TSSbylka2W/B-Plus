pub const TILE: usize = 8;

pub fn monoid_sum_lanes(values: &[i64]) -> i64 {
    let mut lanes = [0_i64; 4];
    let mut index = 0_usize;
    while index + 4 <= values.len() {
        lanes[0] = lanes[0].wrapping_add(values[index]);
        lanes[1] = lanes[1].wrapping_add(values[index + 1]);
        lanes[2] = lanes[2].wrapping_add(values[index + 2]);
        lanes[3] = lanes[3].wrapping_add(values[index + 3]);
        index += 4;
    }
    let mut total = lanes[0]
        .wrapping_add(lanes[1])
        .wrapping_add(lanes[2])
        .wrapping_add(lanes[3]);
    while index < values.len() {
        total = total.wrapping_add(values[index]);
        index += 1;
    }
    total
}

pub fn tiled_matmul_sum(left: &[i64], right: &[i64], rows: usize, cols: usize, inner: usize) -> i64 {
    let mut total = 0_i64;
    let mut ii = 0_usize;
    while ii < rows {
        let i_end = (ii + TILE).min(rows);
        let mut jj = 0_usize;
        while jj < cols {
            let j_end = (jj + TILE).min(cols);
            let mut kk = 0_usize;
            while kk < inner {
                let k_end = (kk + TILE).min(inner);
                let mut i = ii;
                while i < i_end {
                    let mut j = jj;
                    while j < j_end {
                        let mut k = kk;
                        while k < k_end {
                            total = total.wrapping_add(left[i * inner + k] * right[k * cols + j]);
                            k += 1;
                        }
                        j += 1;
                    }
                    i += 1;
                }
                kk = k_end;
            }
            jj = j_end;
        }
        ii = i_end;
    }
    total
}
