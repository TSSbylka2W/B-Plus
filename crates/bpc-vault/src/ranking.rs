use crate::text::{occurrences, stem};
use std::collections::BTreeSet;

pub fn line_tokens(line: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for token in occurrences(line) {
        let stemmed = stem(&token);
        out.insert(token);
        if stemmed.chars().count() >= 2 {
            out.insert(stemmed);
        }
    }
    out
}

pub fn query_terms(text: &str) -> BTreeSet<String> {
    line_tokens(text)
}

pub fn score_text(terms: &BTreeSet<String>, text: &str) -> usize {
    terms.intersection(&line_tokens(text)).count()
}
