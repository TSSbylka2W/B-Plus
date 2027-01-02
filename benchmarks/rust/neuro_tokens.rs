const REGION_WORDS: usize = 163_840;
const BLOCKS_PER_REGION: i64 = 10_240;
const WORDS_PER_BLOCK: usize = 16;

fn galois_add_scalar(a: u32, b: u32) -> u32 {
    let raw = a.wrapping_add(b);
    (raw & 0x7fff_ffff).wrapping_add(raw >> 31)
}

fn read_mask(words: &[u32]) -> [u8; 32] {
    let mut out = [0_u8; 32];
    for index in 0..8 {
        let word = words[index];
        out[index * 4] = (word & 255) as u8;
        out[index * 4 + 1] = ((word >> 8) & 255) as u8;
        out[index * 4 + 2] = ((word >> 16) & 255) as u8;
        out[index * 4 + 3] = ((word >> 24) & 255) as u8;
    }
    out
}

fn write_mask(words: &mut [u32], mask: &[u8; 32]) {
    for index in 0..8 {
        let start = index * 4;
        words[index] = (mask[start] as u32)
            | ((mask[start + 1] as u32) << 8)
            | ((mask[start + 2] as u32) << 16)
            | ((mask[start + 3] as u32) << 24);
    }
}

fn init_region(region: &mut [u32], block_base: i64) {
    let mut block = 0_i64;
    while block < BLOCKS_PER_REGION {
        let global_block = block_base + block;
        let mut word = 0_usize;
        while word < WORDS_PER_BLOCK {
            let value = (global_block
                .wrapping_mul(2_654_435_761)
                .wrapping_add((word as i64).wrapping_mul(2_246_822_519)))
                & 0xffff_ffff;
            region[(block as usize) * WORDS_PER_BLOCK + word] = value as u32;
            word += 1;
        }
        block += 1;
    }
}

fn run_token(region: &mut [u32], token: i64) -> i64 {
    let mut mask = [0_u8; 32];
    for byte in 0..32 {
        let word = region[byte >> 2];
        let shift = (byte & 3) * 8;
        mask[byte] = ((word >> shift) & 255) as u8;
    }
    let mut tv = [0_i64; 8];
    let mut gv = [0_u32; 8];
    for lane in 0..8 {
        let raw = region[8 + lane];
        tv[lane] = (raw as i32) as i64;
        gv[lane] = raw;
    }
    let mut acc: i64 = 0;
    let mut tick = 0_i64;
    while tick < 3 {
        let mut block = 0_i64;
        while block < BLOCKS_PER_REGION {
            let base = (block as usize) * WORDS_PER_BLOCK;
            let first_word = region[base] as i64;
            let mix = (first_word
                ^ (block
                    .wrapping_mul(2_654_435_761)
                    .wrapping_add(token.wrapping_mul(40_503))
                    .wrapping_add(tick.wrapping_mul(977))
                    .wrapping_add(17)))
                & 0xffff_ffff;
            for lane in 0..8 {
                let raw = region[base + 8 + lane];
                let signed = (raw as i32) as i64;
                if signed > tv[lane] {
                    tv[lane] = signed;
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
                acc = (acc * 131 + first_word + (mix & 255)) & 0xffff_ffff;
            }
            block += 1;
        }
        for lane in 0..8 {
            acc = (acc * 131 + tv[lane] + gv[lane] as i64 + 11) & 0xffff_ffff;
        }
        write_mask(&mut region[0..8], &mask);
        tick += 1;
    }
    acc
}

fn main() {
    let mut region: Vec<u32> = vec![0; REGION_WORDS];
    let mut checksum: i64 = 0;
    let mut token = 0_i64;
    while token < 100 {
        let region_buffer = token & 3;
        let slot_index = (token >> 2) & 0xffff_ffff;
        let block_base = region_buffer * 256_000 + slot_index * BLOCKS_PER_REGION;
        init_region(&mut region, block_base);
        let contribution = run_token(&mut region, token);
        checksum = (checksum * 131 + contribution + token * 17 + 5) & 0xffff_ffff;
        token += 1;
    }
    println!("{}", checksum);
}
