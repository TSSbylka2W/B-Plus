fn fill_image(src: &mut [i16]) {
    let mut y: i64 = 0;
    while y < 1024 {
        let row = ((y + 2) * 2080 + 16) as usize;
        let mut x: i64 = 0;
        while x < 2048 {
            let v = (x * 5 + y * 11 + ((x * y) >> 3) + ((x ^ y) & 15)) & 255;
            src[row + x as usize] = v as i16;
            x += 1;
        }
        y += 1;
    }
}

fn blur_horizontal(src: &[i16], tmp: &mut [i16]) {
    let mut row: i64 = 0;
    while row < 1028 {
        let base = (row * 2080) as usize;
        let mut col: i64 = 15;
        while col < 2079 {
            let c = col as usize;
            tmp[base + c] = src[base + c - 1] + src[base + c] + src[base + c + 1];
            col += 1;
        }
        row += 1;
    }
}

fn blur_vertical(tmp: &[i16], blur: &mut [i16]) {
    let mut row: i64 = 1;
    while row < 1027 {
        let top = ((row - 1) * 2080) as usize;
        let mid = (row * 2080) as usize;
        let bot = ((row + 1) * 2080) as usize;
        let mut col: i64 = 15;
        while col < 2079 {
            let c = col as usize;
            blur[mid + c] = tmp[top + c] + tmp[mid + c] + tmp[bot + c];
            col += 1;
        }
        row += 1;
    }
}

fn sobel_edges(blur: &[i16]) -> i64 {
    let mut checksum: i64 = 2166136261;
    let mut row: i64 = 2;
    while row < 1026 {
        let top = ((row - 1) * 2080) as usize;
        let mid = (row * 2080) as usize;
        let bot = ((row + 1) * 2080) as usize;
        let mut col: i64 = 16;
        while col < 2064 {
            let c = col as usize;
            let tl = blur[top + c - 1];
            let tm = blur[top + c];
            let tr = blur[top + c + 1];
            let ml = blur[mid + c - 1];
            let mr = blur[mid + c + 1];
            let bl = blur[bot + c - 1];
            let bm = blur[bot + c];
            let br = blur[bot + c + 1];
            let gx: i16 = (tr + mr + mr + br) - (tl + ml + ml + bl);
            let gy: i16 = (bl + bm + bm + br) - (tl + tm + tm + tr);
            let mut mag: i64 = (gx as i64).abs() + (gy as i64).abs();
            if mag > 255 {
                mag = 255;
            }
            checksum = (checksum * 131 + mag + 17) & 4294967295;
            col += 1;
        }
        row += 1;
    }
    checksum
}

fn main() {
    let mut src = vec![0_i16; 1028 * 2080];
    let mut tmp = vec![0_i16; 1028 * 2080];
    let mut blur = vec![0_i16; 1028 * 2080];
    fill_image(&mut src);
    blur_horizontal(&src, &mut tmp);
    blur_vertical(&tmp, &mut blur);
    let checksum = sobel_edges(&blur);
    println!("{}", checksum);
}
