use crate::store::VaultRef;
use crate::synonyms;
use crate::text::{is_stopword, occurrences, stem};
use std::collections::{BTreeMap, BTreeSet};

const DIRECT_WEIGHT: f64 = 1.0;
const STEM_WEIGHT: f64 = 0.9;
const SYNONYM_WEIGHT: f64 = 0.35;
const PREFIX_WEIGHT: f64 = 0.5;

fn add_variants(input: &str, out: &mut BTreeSet<String>) {
    let raw = input.to_lowercase();
    if raw.chars().count() < 2 || is_stopword(&raw) {
        return;
    }
    out.insert(raw.clone());
    let stemmed = stem(&raw);
    if stemmed.chars().count() >= 2 {
        out.insert(stemmed);
    }
}

pub fn expanded_terms(query: &str) -> BTreeSet<String> {
    let mut base = BTreeSet::new();
    for token in occurrences(query) {
        add_variants(&token, &mut base);
    }
    let mut out = BTreeSet::new();
    for term in &base {
        out.insert(term.clone());
        let (synonyms, _) = synonyms::expand(term);
        for synonym in synonyms {
            out.insert(synonym);
        }
    }
    out
}

pub fn collect_prefixes(query: &str) -> Vec<String> {
    let mut prefixes = BTreeSet::new();
    for token in occurrences(query) {
        for term in [token.clone(), stem(&token)] {
            let (_, found) = synonyms::expand(&term);
            for prefix in found {
                prefixes.insert(prefix);
            }
        }
    }
    prefixes.into_iter().collect()
}

pub fn active_terms(view: &VaultRef<'_>, query: &str) -> Vec<String> {
    let mut terms: BTreeSet<String> = expanded_terms(query)
        .into_iter()
        .filter(|term| view.token_index.contains_key(term.as_str()))
        .collect();
    for prefix in collect_prefixes(query) {
        for key in view.token_index.keys() {
            if key.starts_with(&prefix) {
                terms.insert((*key).to_owned());
            }
        }
    }
    terms.into_iter().collect()
}

fn add_weight(weights: &mut BTreeMap<String, f64>, term: &str, weight: f64) {
    let entry = weights.entry(term.to_owned()).or_insert(0.0);
    if weight > *entry {
        *entry = weight;
    }
}

pub fn weighted_active_terms(view: &VaultRef<'_>, query: &str) -> Vec<(String, f64)> {
    let mut direct: BTreeMap<String, f64> = BTreeMap::new();
    for token in occurrences(query) {
        if token.chars().count() < 2 || is_stopword(&token) {
            continue;
        }
        add_weight(&mut direct, &token, DIRECT_WEIGHT);
        let stemmed = stem(&token);
        if stemmed != token && stemmed.chars().count() >= 2 {
            add_weight(&mut direct, &stemmed, STEM_WEIGHT);
        }
    }
    let mut weights: BTreeMap<String, f64> = BTreeMap::new();
    for (term, weight) in &direct {
        if view.token_index.contains_key(term.as_str()) {
            add_weight(&mut weights, term, *weight);
        }
    }
    for term in direct.keys() {
        let (synonyms, prefixes) = synonyms::expand(term);
        for synonym in synonyms {
            if view.token_index.contains_key(synonym.as_str()) {
                add_weight(&mut weights, &synonym, SYNONYM_WEIGHT);
            }
        }
        for prefix in prefixes {
            for key in view.token_index.keys() {
                if key.starts_with(&prefix) {
                    add_weight(&mut weights, key, PREFIX_WEIGHT);
                }
            }
        }
    }
    weights.into_iter().collect()
}
