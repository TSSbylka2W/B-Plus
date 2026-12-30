pub const REFERENCE_BITPLANE: &str = r"pub fn __FN__(words: &[u64; 4], op: u32, arg: u32) -> u32 {
    match op {
        0 => rank(words, arg),
        1 => select(words, arg),
        2 => total(words),
        _ => u32::MAX,
    }
}

fn rank(words: &[u64; 4], arg: u32) -> u32 {
    if arg > 256 {
        return u32::MAX;
    }
    let full = (arg / 64) as usize;
    let rem = arg % 64;
    let mut total_ones = 0u32;
    for word in words.iter().take(full) {
        total_ones += word.count_ones();
    }
    if rem != 0 && full < 4 {
        let mask = (1u64 << rem) - 1;
        total_ones += (words[full] & mask).count_ones();
    }
    total_ones
}

fn select(words: &[u64; 4], k: u32) -> u32 {
    let mut remaining = k;
    for (index, &word) in words.iter().enumerate() {
        let ones = word.count_ones();
        if remaining < ones {
            let bit = select_word(word, remaining);
            return (index as u32) * 64 + bit;
        }
        remaining -= ones;
    }
    u32::MAX
}

fn select_word(word: u64, k: u32) -> u32 {
    let mut value = word;
    let mut remaining = k;
    let mut base = 0u32;
    let mut span = 32u32;
    while span > 0 {
        let lower_mask = (1u64 << span) - 1;
        let lower = (value & lower_mask).count_ones();
        if remaining >= lower {
            remaining -= lower;
            value >>= span;
            base += span;
        } else {
            value &= lower_mask;
        }
        span >>= 1;
    }
    base
}

fn total(words: &[u64; 4]) -> u32 {
    let mut sum = 0u32;
    for word in words {
        sum += word.count_ones();
    }
    sum
}
";

pub const TEST_BITPLANE: &str = r#"#[cfg(test)]
mod __bpc_v2_bitplane_tests {
    use super::*;

    fn naive_bit(words: &[u64; 4], index: u32) -> bool {
        if index >= 256 {
            return false;
        }
        let word = words[(index / 64) as usize];
        (word >> (index % 64)) & 1 == 1
    }

    fn naive_rank(words: &[u64; 4], arg: u32) -> u32 {
        if arg > 256 {
            return u32::MAX;
        }
        let mut count = 0u32;
        for index in 0..arg {
            if naive_bit(words, index) {
                count += 1;
            }
        }
        count
    }

    fn naive_select(words: &[u64; 4], k: u32) -> u32 {
        let mut seen = 0u32;
        for index in 0..256 {
            if naive_bit(words, index) {
                if seen == k {
                    return index;
                }
                seen += 1;
            }
        }
        u32::MAX
    }

    fn naive_total(words: &[u64; 4]) -> u32 {
        naive_rank(words, 256)
    }

    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *state
    }

    #[test]
    fn swar_rank_select_fuzz_5000() {
        let mut state: u64 = __SEED__;
        let edge = [0u64, u64::MAX, 0x8000_0000_0000_0000, 1];
        assert_eq!(__FN__(&edge, 2, 0), naive_total(&edge));
        for case in 0..5_000_u32 {
            let words = if case % 17 == 0 {
                [next(&mut state), 0, u64::MAX, next(&mut state)]
            } else {
                [next(&mut state), next(&mut state), next(&mut state), next(&mut state)]
            };
            let arg = (next(&mut state) % 300) as u32;
            assert_eq!(__FN__(&words, 0, arg), naive_rank(&words, arg), "rank {case}");
            assert_eq!(__FN__(&words, 2, 0), naive_total(&words), "total {case}");
            let k = (next(&mut state) % u64::from(naive_total(&words) + 2)) as u32;
            assert_eq!(__FN__(&words, 1, k), naive_select(&words, k), "select {case}");
        }
    }

    #[test]
    fn swar_invalid_op_is_max() {
        let words = [0u64; 4];
        assert_eq!(__FN__(&words, 9, 0), u32::MAX);
        assert_eq!(__FN__(&words, 0, 257), u32::MAX);
        assert_eq!(__FN__(&words, 1, 0), u32::MAX);
    }
}
"#;
