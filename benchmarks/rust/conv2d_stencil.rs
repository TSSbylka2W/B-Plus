fn main() {
    let width: i64 = 160;
    let height: i64 = 160;
    let cells: i64 = 25_600;
    let mut src = vec![0_i64; cells as usize];
    let mut dst = vec![0_i64; cells as usize];
    let mut i: i64 = 0;
    while i < cells {
        let value = i
            .wrapping_mul(1_103_515_245)
            .wrapping_add(12_345)
            .wrapping_shr(8)
            & 255;
        src[i as usize] = value;
        dst[i as usize] = value;
        i += 1;
    }
    let mut iter: i64 = 0;
    while iter < 1024 {
        let mut y: i64 = 1;
        while y < height - 1 {
            let row = y * width;
            let mut x: i64 = 1;
            while x < width - 1 {
                let p = (row + x) as usize;
                let w = width as usize;
                let sum = src[p - w - 1]
                    + 2 * src[p - w]
                    + src[p - w + 1]
                    + 2 * src[p - 1]
                    + 4 * src[p]
                    + 2 * src[p + 1]
                    + src[p + w - 1]
                    + 2 * src[p + w]
                    + src[p + w + 1];
                dst[p] = (sum >> 4) & 65_535;
                x += 1;
            }
            y += 1;
        }
        std::mem::swap(&mut src, &mut dst);
        iter += 1;
    }
    let mut checksum: i64 = 0;
    let mut y: i64 = 1;
    while y < height - 1 {
        let row = y * width;
        let mut x: i64 = 1;
        while x < width - 1 {
            checksum = checksum
                .wrapping_mul(131)
                .wrapping_add(src[(row + x) as usize])
                & 0xffff_ffff;
            x += 1;
        }
        y += 1;
    }
    println!("{}", checksum);
}
