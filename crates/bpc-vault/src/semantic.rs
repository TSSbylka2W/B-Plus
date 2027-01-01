use crate::text::occurrences;
use std::collections::HashSet;

pub type Trigram = (u32, u32, u32);

pub fn trigrams(text: &str) -> HashSet<Trigram> {
    let mut out = HashSet::new();
    for token in occurrences(text) {
        push_trigrams(&token, &mut out);
    }
    out
}

pub fn push_trigrams(token: &str, out: &mut HashSet<Trigram>) {
    let chars: Vec<u32> = token.chars().map(u32::from).collect();
    for window in chars.windows(3) {
        out.insert((window[0], window[1], window[2]));
    }
}

pub fn cosine(left: &HashSet<Trigram>, right: &HashSet<Trigram>) -> f64 {
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    let common = left.intersection(right).count();
    if common == 0 {
        return 0.0;
    }
    let common = f64::from(u32::try_from(common).unwrap_or(u32::MAX));
    let left_len = f64::from(u32::try_from(left.len()).unwrap_or(u32::MAX));
    let right_len = f64::from(u32::try_from(right.len()).unwrap_or(u32::MAX));
    common / (left_len * right_len).sqrt()
}

#[cfg(test)]
mod tests {
    use super::{cosine, trigrams};

    #[test]
    fn trigram_cosine_matches_related_forms() {
        let query = trigrams("отрицательный указатель");
        let note = trigrams("указатель на отрицательный адрес");
        assert!(cosine(&query, &note) > 0.2);
        assert!(cosine(&query, &trigrams("zero comments lints deny")) < 0.1);
    }
}
