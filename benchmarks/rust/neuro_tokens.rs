fn galois_add_scalar(a: u32, b: u32) -> u32 {
    let raw = a.wrapping_add(b);
    (raw & 0x7fff_ffff).wrapping_add(raw >> 31)
}

fn read_mask(words: &[u32]) -> [u8; 32] {
    let mut out = [0_u8; 32];
    for (index, word) in words.iter().take(8).enumerate() {
        out[index * 4..index * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    out
}

fn write_mask(words: &mut [u32], mask: &[u8; 32]) {
    for index in 0..8 {
        let start = index * 4;
        words[index] = u32::from_le_bytes([
            mask[start],
            mask[start + 1],
            mask[start + 2],
            mask[start + 3],
        ]);
    }
}

fn init_buffer(words: &mut [u32], buffer_id: i64) {
    for b in 0..256_000i64 {
        let gid = buffer_id * 256_000 + b;
        let base = (b as usize) * 16;
        for j in 0..16i64 {
            let value = (gid * 2_654_435_761i64 + j * 2_246_822_519i64) & 0xffff_ffff;
            words[base + j as usize] = value as u32;
        }
    }
}

fn run_token(region: &mut [u32], token: i64) -> i64 {
    let mut mask = read_mask(&region[0..8]);
    let mut tv = [0_i32; 8];
    let mut gv = [0_u32; 8];
    for lane in 0..8 {
        let raw = region[8 + lane];
        tv[lane] = raw as i32;
        gv[lane] = raw;
    }
    let mut acc: i64 = 0;
    for tick in 0..3i64 {
        for k in 0..10_240i64 {
            let base = (k as usize) * 16;
            let word = region[base] as i64;
            let mix = (word ^ (k * 2_654_435_761 + token * 40_503 + tick * 977 + 17)) & 0xffff_ffff;
            for lane in 0..8 {
                let raw = region[base + 8 + lane];
                let incoming = raw as i32;
                if incoming > tv[lane] {
                    tv[lane] = incoming;
                }
                gv[lane] = galois_add_scalar(gv[lane], raw);
            }
            if mix % 100 < 2 {
                let bm = read_mask(&region[base..base + 8]);
                let drop = read_mask(&region[base + 8..base + 16]);
                for byte in 0..32 {
                    mask[byte] = mask[byte].saturating_add(bm[byte]);
                    mask[byte] = mask[byte].saturating_sub(drop[byte]);
                }
                let i1 = (mix & 31) as usize;
                let i2 = ((mix >> 5) & 31) as usize;
                acc = (acc * 131 + mask[i1] as i64 + mask[i2] as i64) & 0xffff_ffff;
            } else {
                acc = (acc * 131 + word + (mix & 255)) & 0xffff_ffff;
            }
        }
        for lane in 0..8 {
            acc = (acc * 131 + tv[lane] as i64 + gv[lane] as i64 + 11) & 0xffff_ffff;
        }
        write_mask(&mut region[0..8], &mask);
    }
    acc
}

fn main() {
    let mut buffers: Vec<Vec<u32>> = Vec::with_capacity(4);
    for _ in 0..4 {
        buffers.push(vec![0_u32; 4_096_000]);
    }
    for (buffer_id, buffer) in buffers.iter_mut().enumerate() {
        init_buffer(buffer, buffer_id as i64);
    }
    let mut checksum: i64 = 0;
    for token in 0..100i64 {
        let buffer_id = (token & 3) as usize;
        let slot = (token >> 2) as usize;
        let start = slot * 163_840;
        let region = &mut buffers[buffer_id][start..start + 163_840];
        let contribution = run_token(region, token);
        checksum = (checksum * 131 + contribution + token * 17 + 5) & 0xffff_ffff;
    }
    println!("{}", checksum);
}
