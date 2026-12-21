fn hash_at(inp: &[u8], pos: usize) -> usize {
    let b0 = inp[pos] as i64;
    let b1 = inp[pos + 1] as i64;
    let b2 = inp[pos + 2] as i64;
    (((b0 * 251 + b1) * 251 + b2) & 32767) as usize
}

fn match_len(inp: &[u8], a: usize, b: usize, n: usize, cap: usize) -> usize {
    let mut len: usize = 0;
    while len < cap && b + len < n && inp[a + len] == inp[b + len] {
        len += 1;
    }
    len
}

fn main() {
    let n: usize = 262_144;
    let mut inp = vec![0_u8; n];
    let mut prev = vec![0_i64; n];
    let mut heads = vec![-1_i64; 32768];
    let mut out: Vec<i64> = vec![0; n];
    let rounds: i64 = 4;
    let mut checksum: i64 = 0;
    let mut round: i64 = 0;
    while round < rounds {
        let mut state: i64 = 12345 + round * 7919;
        let mut k: usize = 0;
        while k < n {
            state = state
                .wrapping_mul(1_103_515_245)
                .wrapping_add(12_345)
                & 2_147_483_647;
            inp[k] = ((state >> 16) & 255) as u8;
            k += 1;
        }
        for slot in heads.iter_mut() {
            *slot = -1;
        }
        let mut i: usize = 0;
        let mut tokens: i64 = 0;
        let mut literals: i64 = 0;
        let mut matches: i64 = 0;
        while i < n {
            let mut best_len: usize = 0;
            let mut best_off: i64 = 0;
            if i + 2 < n {
                let hash = hash_at(&inp, i);
                let mut cand: i64 = heads[hash];
                prev[i] = cand;
                heads[hash] = i as i64;
                let mut steps: i64 = 0;
                while cand >= 0 && steps < 12 {
                    let c = cand as usize;
                    let distance = (i - c) as i64;
                    if distance > 65_535 {
                        cand = -1;
                    } else if inp[c] == inp[i] && inp[c + 1] == inp[i + 1] {
                        let length = match_len(&inp, c, i, n, 32);
                        if length > best_len {
                            best_len = length;
                            best_off = distance;
                        }
                        cand = prev[c];
                        steps += 1;
                    } else {
                        cand = prev[c];
                        steps += 1;
                    }
                }
            }
            if best_len >= 4 {
                let token = -(best_off * 64 + best_len as i64);
                out[tokens as usize] = token;
                tokens += 1;
                matches += 1;
                let mut j: usize = 1;
                while j < best_len {
                    if i + j + 2 < n {
                        let hash2 = hash_at(&inp, i + j);
                        prev[i + j] = heads[hash2];
                        heads[hash2] = (i + j) as i64;
                    }
                    j += 1;
                }
                checksum = (checksum
                    .wrapping_mul(1_103_515_245)
                    .wrapping_add(token & 0xffff_ffff)
                    .wrapping_add(12_345))
                    & 0xffff_ffff;
                i += best_len;
            } else {
                let token = inp[i] as i64 + 1;
                out[tokens as usize] = token;
                tokens += 1;
                literals += 1;
                checksum = (checksum
                    .wrapping_mul(1_103_515_245)
                    .wrapping_add(token)
                    .wrapping_add(12_345))
                    & 0xffff_ffff;
                i += 1;
            }
        }
        checksum = (checksum
            + tokens * 17
            + literals * 3
            + matches * 29
            + (out[0] & 255))
            & 0xffff_ffff;
        round += 1;
    }
    println!("{}", checksum);
}
