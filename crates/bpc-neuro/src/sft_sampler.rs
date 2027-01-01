pub const SAMPLE_TEMPERATURE: f32 = 0.7;
pub const SAMPLE_TOP_P: f32 = 0.85;
pub const SAMPLE_TOP_K: usize = 15;
pub const NO_REPEAT_NGRAM_SIZE: usize = 2;
const SAMPLE_REPETITION: f32 = 0.2;

fn mix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

pub fn seed_for_base(base: &[f32]) -> u64 {
    let mut seed = 0x243F_6A88_85A3_08D3_u64;
    for (index, value) in base.iter().enumerate() {
        seed = mix64(seed ^ u64::from(value.to_bits()).wrapping_add(crate::usize_to_u64(index)));
    }
    seed
}

fn unit_roll(seed: u64, step: usize, prev: usize) -> f32 {
    let mixed = mix64(
        seed ^ crate::usize_to_u64(step).rotate_left(17)
            ^ crate::usize_to_u64(prev).rotate_left(41),
    );
    let scaled = u16::try_from(mixed % 10_000).unwrap_or(0);
    f32::from(scaled) / 10_000.0
}

pub fn blocked_ngram_tokens(history: &[u32]) -> Vec<u32> {
    if NO_REPEAT_NGRAM_SIZE != 2 || history.len() < 2 {
        return Vec::new();
    }
    let last = history[history.len() - 1];
    let mut blocked = Vec::new();
    for index in 0..history.len() - 1 {
        if history[index] == last {
            let next = history[index + 1];
            if !blocked.contains(&next) {
                blocked.push(next);
            }
        }
    }
    blocked
}

pub fn sample_index(
    probs: &[f32],
    tokens: &[u32],
    recent: &[u32],
    seed: u64,
    step: usize,
    prev: usize,
) -> Option<(usize, f32)> {
    let blocked = blocked_ngram_tokens(recent);
    let mut candidates: Vec<(f32, usize)> = Vec::with_capacity(probs.len());
    let mut fallback: Vec<(f32, usize)> = Vec::new();
    for (index, value) in probs.iter().enumerate() {
        if !value.is_finite() || *value <= 0.0 {
            continue;
        }
        let mut adjusted = *value;
        let token = tokens.get(index).copied();
        if let Some(value) = token
            && recent.contains(&value)
        {
            adjusted *= SAMPLE_REPETITION;
        }
        let weight = adjusted.clamp(0.0, 1.0).powf(1.0 / SAMPLE_TEMPERATURE);
        if token.is_some_and(|value| blocked.contains(&value)) {
            fallback.push((weight, index));
        } else {
            candidates.push((weight, index));
        }
    }
    if candidates.is_empty() {
        candidates = fallback;
    }
    candidates.sort_by(|left, right| {
        right
            .0
            .total_cmp(&left.0)
            .then_with(|| left.1.cmp(&right.1))
    });
    candidates.truncate(SAMPLE_TOP_K);
    let total: f32 = candidates.iter().map(|(weight, _)| *weight).sum();
    if !total.is_finite() || total <= 0.0 {
        let &(weight, index) = candidates.first()?;
        return Some((index, probs.get(index).copied().unwrap_or(weight)));
    }
    let threshold = total * SAMPLE_TOP_P;
    let mut cumulative = 0.0_f32;
    let mut nucleus: Vec<(f32, usize)> = Vec::with_capacity(candidates.len());
    for (weight, index) in candidates {
        cumulative += weight;
        nucleus.push((weight, index));
        if cumulative >= threshold {
            break;
        }
    }
    let roll = unit_roll(seed, step, prev) * cumulative;
    let mut cursor = roll;
    for (weight, index) in &nucleus {
        if cursor <= *weight {
            return Some((*index, probs.get(*index).copied().unwrap_or(0.0)));
        }
        cursor -= *weight;
    }
    let &(_, index) = nucleus.last()?;
    Some((index, probs.get(index).copied().unwrap_or(0.0)))
}

#[cfg(test)]
mod tests {
    use super::{SAMPLE_TOP_K, sample_index, seed_for_base};
    use std::collections::BTreeSet;

    #[test]
    fn sampler_is_deterministic_for_same_seed() {
        let probs = [0.4_f32, 0.3, 0.2, 0.1];
        let tokens = [10_u32, 11, 12, 13];
        let seed = seed_for_base(&[0.25_f32, 0.5, 0.125]);
        let first = sample_index(&probs, &tokens, &[], seed, 3, 1);
        let second = sample_index(&probs, &tokens, &[], seed, 3, 1);
        assert_eq!(first.map(|item| item.0), second.map(|item| item.0));
        assert!(first.is_some());
    }

    #[test]
    fn sampler_explores_alternatives_when_distribution_is_flat() {
        let probs = [0.25_f32; 8];
        let tokens = [1_u32, 2, 3, 4, 5, 6, 7, 8];
        let mut distinct = BTreeSet::new();
        for seed in 0..32_u64 {
            let mixed = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            if let Some((index, _)) = sample_index(&probs, &tokens, &[], mixed, 0, 0) {
                distinct.insert(index);
            }
        }
        assert!(distinct.len() > 1);
    }

    #[test]
    fn no_repeat_ngram_blocks_repeated_bigram() {
        let history = [5_u32, 7, 9, 5];
        assert_eq!(super::blocked_ngram_tokens(&history), vec![7]);
        let probs = [0.45_f32, 0.45, 0.1];
        let tokens = [9_u32, 7, 11];
        for seed in 0..32_u64 {
            let mixed = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let Some((index, _)) = sample_index(&probs, &tokens, &[5, 7, 9, 5], mixed, 0, 0) else {
                continue;
            };
            assert_ne!(tokens[index], 7);
        }
    }

    #[test]
    fn sampler_respects_top_k_window() {
        let mut probs = [0.0_f32; 40];
        for (index, value) in probs.iter_mut().enumerate() {
            *value = 0.4_f32.powi(i32::try_from(index).unwrap_or(0));
        }
        let tokens: Vec<u32> = (0..40_u32).collect();
        for seed in 0..64_u64 {
            let Some((index, _)) = sample_index(&probs, &tokens, &[], seed, 1, 2) else {
                continue;
            };
            assert!(index < SAMPLE_TOP_K);
        }
    }
}
