const IMAGE_HEIGHT: i64 = 1024;
const IMAGE_WIDTH: i64 = 2048;
const STRIDE: i64 = 2080;
const ROWS: i64 = 1028;
const LOW_BYTE_MASK: i64 = 255;
const INDEX_MASK: i64 = 4_194_303;
const TEMP_OFFSET: i64 = 4_276_480;
const BLUR_OFFSET: i64 = 8_552_960;
const SEED: i64 = 2_166_136_261;
const HASH_MUL: i64 = 131;
const HASH_ADD: i64 = 17;

fn read_word(buf: &[u8], byte_offset: i64) -> i64 {
    let offset = byte_offset as usize;
    (buf[offset] as i64) | ((buf[offset + 1] as i64) << 8)
}

fn write_word(buf: &mut [u8], byte_offset: i64, value: i64) {
    let offset = byte_offset as usize;
    buf[offset] = (value & LOW_BYTE_MASK) as u8;
    buf[offset + 1] = ((value >> 8) & LOW_BYTE_MASK) as u8;
}

fn fill_image(buf: &mut [u8]) {
    let mut y: i64 = 0;
    while y < IMAGE_HEIGHT {
        let row_base = (y + 2) * STRIDE + 16;
        let mut x: i64 = 0;
        while x < IMAGE_WIDTH {
            let value = (x * 5
                + y * 11
                + (((x * y) & 0xffff_ffff) >> 3)
                + ((x ^ y) & 15))
                & LOW_BYTE_MASK;
            let pixel_index = (row_base + x) & INDEX_MASK;
            write_word(buf, pixel_index * 2, value);
            x += 1;
        }
        y += 1;
    }
}

fn blur_horizontal(buf: &mut [u8]) {
    let mut row: i64 = 0;
    while row < ROWS {
        let row_offset = row * STRIDE;
        let mut col: i64 = 15;
        while col < 2079 {
            let index = row_offset + col;
            let left = read_word(buf, ((index - 1) & INDEX_MASK) * 2);
            let mid = read_word(buf, (index & INDEX_MASK) * 2);
            let right = read_word(buf, ((index + 1) & INDEX_MASK) * 2);
            let out_byte = TEMP_OFFSET + (index & INDEX_MASK) * 2;
            write_word(buf, out_byte, left + mid + right);
            col += 1;
        }
        row += 1;
    }
}

fn blur_vertical(buf: &mut [u8]) {
    let mut row: i64 = 1;
    while row < 1027 {
        let top_offset = (row - 1) * STRIDE;
        let mid_offset = row * STRIDE;
        let bot_offset = (row + 1) * STRIDE;
        let mut col: i64 = 15;
        while col < 2079 {
            let top = read_word(buf, TEMP_OFFSET + ((top_offset + col) & INDEX_MASK) * 2);
            let mid = read_word(buf, TEMP_OFFSET + ((mid_offset + col) & INDEX_MASK) * 2);
            let bot = read_word(buf, TEMP_OFFSET + ((bot_offset + col) & INDEX_MASK) * 2);
            let out_byte = BLUR_OFFSET + ((mid_offset + col) & INDEX_MASK) * 2;
            write_word(buf, out_byte, top + mid + bot);
            col += 1;
        }
        row += 1;
    }
}

fn sobel_edges(buf: &[u8]) -> i64 {
    let mut checksum: i64 = SEED;
    let mut row: i64 = 2;
    while row < 1026 {
        let top_row = (row - 1) * STRIDE;
        let mid_row = row * STRIDE;
        let bot_row = (row + 1) * STRIDE;
        let mut col: i64 = 16;
        while col < 2064 {
            let tl = read_word(buf, BLUR_OFFSET + ((top_row + col - 1) & INDEX_MASK) * 2);
            let tm = read_word(buf, BLUR_OFFSET + ((top_row + col) & INDEX_MASK) * 2);
            let tr = read_word(buf, BLUR_OFFSET + ((top_row + col + 1) & INDEX_MASK) * 2);
            let ml = read_word(buf, BLUR_OFFSET + ((mid_row + col - 1) & INDEX_MASK) * 2);
            let mr = read_word(buf, BLUR_OFFSET + ((mid_row + col + 1) & INDEX_MASK) * 2);
            let bl = read_word(buf, BLUR_OFFSET + ((bot_row + col - 1) & INDEX_MASK) * 2);
            let bm = read_word(buf, BLUR_OFFSET + ((bot_row + col) & INDEX_MASK) * 2);
            let br = read_word(buf, BLUR_OFFSET + ((bot_row + col + 1) & INDEX_MASK) * 2);
            let gx = (tr + mr + mr + br) - (tl + ml + ml + bl);
            let gy = (bl + bm + bm + br) - (tl + tm + tm + tr);
            let mut mag = gx.abs() + gy.abs();
            if mag > 255 {
                mag = 255;
            }
            checksum = (checksum * HASH_MUL + mag + HASH_ADD) & 0xffff_ffff;
            col += 1;
        }
        row += 1;
    }
    checksum
}

fn main() {
    let total_bytes = (ROWS * STRIDE) * 2 * 3;
    let mut buf = vec![0_u8; total_bytes as usize];
    fill_image(&mut buf);
    blur_horizontal(&mut buf);
    blur_vertical(&mut buf);
    let checksum = sobel_edges(&buf);
    println!("{}", checksum);
}
