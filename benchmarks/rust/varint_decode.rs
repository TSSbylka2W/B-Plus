fn main() {
    let payload: usize = 3_000_000;
    let total = 16 + payload;
    let mut data = vec![0_u8; total];
    data[0] = 66;
    data[1] = 80;
    data[2] = 76;
    data[3] = 85;
    data[4] = 64;
    data[5] = 66;
    data[6] = 15;
    data[7] = 0;
    data[8] = 7;
    let mut k: usize = 0;
    while k < payload {
        let value: i64 = ((k as i64) >> 1) & 2_097_151;
        let off = 16 + k;
        data[off] = ((value & 127) | 128) as u8;
        data[off + 1] = (((value >> 7) & 127) | 128) as u8;
        data[off + 2] = ((value >> 14) & 127) as u8;
        k += 3;
    }
    let magic = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as i64;
    let count = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as i64;
    let seed = u64::from_le_bytes([
        data[8], data[9], data[10], data[11], data[12], data[13], data[14], data[15],
    ]) as i64;
    let mut pos: usize = 16;
    let mut acc: i64 = 0;
    let mut decoded: i64 = 0;
    while pos < total {
        let b0 = data[pos] as i64;
        let b1 = data[pos + 1] as i64;
        let b2 = data[pos + 2] as i64;
        let value = (b0 & 127) | ((b1 & 127) << 7) | (b2 << 14);
        acc += value + (magic & 7) + (seed & 3) + (count & 1);
        decoded += 1;
        pos += 3;
    }
    println!("{}", acc + decoded);
}
