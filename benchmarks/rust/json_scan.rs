fn main() {
    let mut buf32 = [0_u8; 32];
    for (i, slot) in buf32.iter_mut().enumerate() {
        *slot = i as u8;
    }
    let mut buf16 = [0_u8; 16];
    for (i, slot) in buf16.iter_mut().enumerate() {
        *slot = i as u8;
    }
    let rev: [u8; 16] = [15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0];
    let mut acc: i64 = 0;
    let mut i: i64 = 0;
    while i < 2_500_000 {
        let p = (i & 31) as usize;
        let q = (i & 15) as usize;
        buf32[p] = (i % 251) as u8;
        buf16[q] = (i % 239) as u8;
        let mut mask: u32 = 0;
        for (index, value) in buf32.iter().enumerate() {
            if *value == 34 {
                mask |= 1_u32 << index;
            }
        }
        let mut r = [0_u8; 16];
        for index in 0..16 {
            let selector = buf16[index];
            r[index] = if selector & 128 != 0 {
                0
            } else {
                rev[(selector & 15) as usize]
            };
        }
        acc += (mask as i64) * 7 + (r[q] as i64) + (buf32[p] as i64) + ((mask as i64) & 15);
        i += 1;
    }
    println!("{}", acc);
}
