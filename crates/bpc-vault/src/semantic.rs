use crate::text::occurrences;
use std::collections::BTreeSet;

pub fn trigrams(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for token in occurrences(text) {
        let chars: Vec<char> = token.chars().collect();
        for window in chars.windows(3) {
            out.insert(window.iter().collect());
        }
    }
    out
}

pub fn cosine(left: &BTreeSet<String>, right: &BTreeSet<String>) -> f64 {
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
