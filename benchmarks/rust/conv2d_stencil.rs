fn main() {
    let width: i64 = 160;
    let cells: i64 = 25_600;
    let mut arena: Vec<i64> = vec![0; (cells * 2) as usize];
    let mut src_offset: i64 = 0;
    let mut dst_offset: i64 = cells;
    let mut i: i64 = 0;
    while i < cells {
        let value = ((i
            .wrapping_mul(1_103_515_245)
            .wrapping_add(12_345))
            >> 8)
            & 255;
        arena[i as usize] = value;
        arena[(cells + i) as usize] = value;
        i += 1;
    }
    let mut iteration: i64 = 0;
    while iteration < 1024 {
        let mut y: i64 = 1;
        while y < 159 {
            let row = y * width;
            let mut x: i64 = 1;
            while x < 159 {
                let p = (row + x) as usize;
                let s = src_offset as usize;
                let w = width as usize;
                let sum = arena[s + p - w - 1]
                    + 2 * arena[s + p - w]
                    + arena[s + p - w + 1]
                    + 2 * arena[s + p - 1]
                    + 4 * arena[s + p]
                    + 2 * arena[s + p + 1]
                    + arena[s + p + w - 1]
                    + 2 * arena[s + p + w]
                    + arena[s + p + w + 1];
                arena[(dst_offset + row + x) as usize] = (sum >> 4) & 65_535;
                x += 1;
            }
            y += 1;
        }
        let previous = src_offset;
        src_offset = dst_offset;
        dst_offset = previous;
        iteration += 1;
    }
    let mut checksum: i64 = 0;
    let mut check_y: i64 = 1;
    while check_y < 159 {
        let row = check_y * width;
        let mut check_x: i64 = 1;
        while check_x < 159 {
            let value = arena[(src_offset + row + check_x) as usize];
            checksum = (checksum * 131 + value) & 4_294_967_295;
            check_x += 1;
        }
        check_y += 1;
    }
    println!("{}", checksum);
}
