use crate::bitplane::BitPlane;
use crate::semantic::trigrams;
use crate::similarity::ref_bitplane;
use crate::store::NodeRef;
use crate::text::{combined_text, occurrences, stem};
use std::collections::{BTreeMap, BTreeSet};

pub struct DocFields {
    pub index: usize,
    pub body_len: usize,
    pub counts: BTreeMap<String, usize>,
    pub header: BTreeSet<String>,
    pub tags: BTreeSet<String>,
    pub trigrams: BTreeSet<String>,
    pub plane: BitPlane,
}

pub fn term_counts(text: &str) -> (usize, BTreeMap<String, usize>) {
    let mut counts = BTreeMap::new();
    let mut length = 0_usize;
    for token in occurrences(text) {
        length += 1;
        *counts.entry(token.clone()).or_insert(0) += 1;
        let stemmed = stem(&token);
        if stemmed != token && stemmed.chars().count() >= 2 {
            *counts.entry(stemmed).or_insert(0) += 1;
        }
    }
    (length, counts)
}

fn token_set(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for token in occurrences(text) {
        out.insert(token.clone());
        let stemmed = stem(&token);
        if stemmed.chars().count() >= 2 {
            out.insert(stemmed);
        }
    }
    out
}

pub fn doc_fields(node: &NodeRef<'_>, index: usize) -> DocFields {
    let (body_len, counts) = term_counts(node.body);
    let header = token_set(&combined_text(node.id, node.title, "", ""));
    let tags_text = node.tags.replace('\u{1f}', " ");
    DocFields {
        index,
        body_len,
        counts,
        header,
        tags: token_set(&tags_text),
        trigrams: trigrams(&combined_text(node.id, node.title, &tags_text, node.body)),
        plane: ref_bitplane(node),
    }
}
