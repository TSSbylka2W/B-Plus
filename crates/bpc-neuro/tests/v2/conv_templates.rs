pub const REFERENCE_CONV: &str = r"pub fn __FN__(dims: &[usize; 5], input: &[i64], kernel: &[i64], out: &mut [i64]) -> u64 {
    let d0 = match dims.get(0) {
        Some(value) => *value,
        None => return 0,
    };
    let d1 = match dims.get(1) {
        Some(value) => *value,
        None => return 0,
    };
    let d2 = match dims.get(2) {
        Some(value) => *value,
        None => return 0,
    };
    let d3 = match dims.get(3) {
        Some(value) => *value,
        None => return 0,
    };
    let d4 = match dims.get(4) {
        Some(value) => *value,
        None => return 0,
    };
    if d0 == 0 || d1 == 0 || d2 == 0 || d3 == 0 || d4 == 0 {
        return 0;
    }
    if d0 > 1_000_000 || d1 > 1_000_000 || d2 > 1_000_000 || d3 > 1_000_000 || d4 > 1_000_000 {
        return 0;
    }
    let shape = [d0, d1, d2, d3, d4];
    let total = match volume(&shape) {
        Some(value) => value,
        None => return 0,
    };
    if total > out.len() {
        return 0;
    }
    let mut t = 0usize;
    while t < total {
        let mut block = 0usize;
        let mut tile = [0i64; 8];
        while block < 8 && t + block < total {
            let value = conv_value(input, kernel, shape, t + block);
            tile_set(&mut tile, block, value);
            block += 1;
        }
        let mut w = 0usize;
        while w < block {
            if let Some(slot) = out.get_mut(t + w) {
                *slot = tile_get(&tile, w);
            }
            w += 1;
        }
        t += block;
    }
    let mut hash = 0xcbf29ce484222325u64;
    let mut i = 0usize;
    while i < total {
        let value = out.get(i).copied().unwrap_or(0);
        hash = (hash ^ (value as u64)).wrapping_mul(0x100000001b3);
        i += 1;
    }
    hash
}

fn volume(shape: &[usize; 5]) -> Option<usize> {
    let mut total = 1usize;
    let mut i = 0usize;
    while i < 5 {
        total = total.checked_mul(*shape.get(i)?)?;
        i += 1;
    }
    Some(total)
}

fn tile_get(tile: &[i64], index: usize) -> i64 {
    tile.get(index).copied().unwrap_or(0)
}

fn tile_set(tile: &mut [i64], index: usize, value: i64) {
    if let Some(cell) = tile.get_mut(index) {
        *cell = value;
    }
}

fn coord(index: usize, span: usize) -> usize {
    if span == 0 {
        return 0;
    }
    index % span
}

fn conv_value(input: &[i64], kernel: &[i64], shape: [usize; 5], index: usize) -> i64 {
    let d0 = shape[0];
    let d1 = shape[1];
    let d2 = shape[2];
    let d3 = shape[3];
    let d4 = shape[4];
    let c4 = coord(index, d4);
    let rest4 = if d4 == 0 { 0 } else { index / d4 };
    let c3 = coord(rest4, d3);
    let rest3 = if d3 == 0 { 0 } else { rest4 / d3 };
    let c2 = coord(rest3, d2);
    let rest2 = if d2 == 0 { 0 } else { rest3 / d2 };
    let c1 = coord(rest2, d1);
    let rest1 = if d1 == 0 { 0 } else { rest2 / d1 };
    let c0 = coord(rest1, d0);
    let mut sum = 0i64;
    let mut k = 0usize;
    while k < 243 {
        let o4 = k % 3;
        let k1 = k / 3;
        let o3 = k1 % 3;
        let k2 = k1 / 3;
        let o2 = k2 % 3;
        let k3 = k2 / 3;
        let o1 = k3 % 3;
        let o0 = k3 / 3;
        let p0 = c0 as i64 + o0 as i64 - 1;
        let p1 = c1 as i64 + o1 as i64 - 1;
        let p2 = c2 as i64 + o2 as i64 - 1;
        let p3 = c3 as i64 + o3 as i64 - 1;
        let p4 = c4 as i64 + o4 as i64 - 1;
        if p0 >= 0 && p1 >= 0 && p2 >= 0 && p3 >= 0 && p4 >= 0
            && p0 < d0 as i64 && p1 < d1 as i64 && p2 < d2 as i64 && p3 < d3 as i64 && p4 < d4 as i64
        {
            let off = ((((p0 as usize) * d1 + p1 as usize) * d2 + p2 as usize) * d3 + p3 as usize) * d4 + p4 as usize;
            let sample = input.get(off).copied().unwrap_or(0);
            let weight = kernel.get(k).copied().unwrap_or(0);
            sum = sum.wrapping_add(sample.wrapping_mul(weight));
        }
        k += 1;
    }
    sum
}
";
