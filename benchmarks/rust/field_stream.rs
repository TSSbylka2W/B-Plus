fn mix(a: &[u8; 32], b: &[u8; 32]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let mut j = 0;
    while j < 32 {
        out[j] = (a[j] ^ b[j]).wrapping_add(a[j] & b[j]);
        j += 1;
    }
    out
}

fn bump(x: i64) -> i64 {
    return x.wrapping_mul(3).wrapping_add(1);
}

fn main() {
    let raw: [u8; 32] = [
        17, 0, 4, 0, 9, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0,
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
    ];
    let tag = u16::from_le_bytes([raw[0], raw[1]]) as i64;
    let count = u16::from_le_bytes([raw[2], raw[3]]) as i64;
    let seed = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]) as i64;
    let value = u64::from_le_bytes([
        raw[8], raw[9], raw[10], raw[11], raw[12], raw[13], raw[14], raw[15],
    ]) as i64;
    let mut plane = raw;
    let mut acc: i64 = 0;
    let mut i: i64 = 0;
    while i < 3_000_000 {
        let mut inverted = [0u8; 32];
        let mut x = [0u8; 32];
        let mut j = 0;
        while j < 32 {
            inverted[j] = !plane[j];
            x[j] = plane[j] ^ inverted[j];
            j += 1;
        }
        let mut shifted = [0u8; 32];
        j = 0;
        while j < 32 {
            shifted[j] = x[j].wrapping_add(plane[j]);
            j += 1;
        }
        let mixed = mix(&plane, &shifted);
        plane = mixed;
        let lane = plane[(i & 31) as usize] as i64;
        let base = value
            .wrapping_add(tag)
            .wrapping_add(count)
            .wrapping_add(seed)
            .wrapping_add(i);
        let pipe = bump(bump(base));
        let bucket = if pipe % 5 == 0 {
            7
        } else if pipe % 3 == 0 {
            3
        } else if pipe > 50000 {
            2
        } else {
            1
        };
        acc = acc
            .wrapping_add(lane)
            .wrapping_add(bucket)
            .wrapping_add(pipe & 255);
        i += 1;
    }
    println!("{}", acc);
}
