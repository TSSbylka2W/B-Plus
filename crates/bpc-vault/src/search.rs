use crate::bitplane::BitPlane;
use crate::fields::{DocFields, cached_docs};
use crate::queryboost::{QuerySignals, boost, signals};
use crate::search_activation::activation_map;
use crate::semantic::{Trigram, cosine, trigrams};
use crate::store::{NodeRef, VaultRef};
use crate::terms::weighted_active_terms;
use std::collections::BTreeMap;

const K1: f64 = 1.2;
const B: f64 = 0.75;
const HEADER_WEIGHT: f64 = 4.0;
const TAG_WEIGHT: f64 = 3.0;
const RULE_BONUS: f64 = 2.0;
const ACTIVATION_CAP: f64 = 6.0;
const ECODE_BONUS: f64 = 12.0;
const MAX_SEEDS: usize = 3;

fn is_source_node(layer: u8, id: &str) -> bool {
    layer == 7 && id.starts_with("src-")
}

pub fn layer_tier(layer: u8, id: &str) -> u8 {
    if layer == 3 || layer == 4 {
        2
    } else {
        u8::from(!is_source_node(layer, id))
    }
}

fn layer_weight(layer: u8, id: &str, direct: bool, code_query: bool) -> f64 {
    if is_source_node(layer, id) {
        return if direct { 0.9 } else { 0.12 };
    }
    if id.starts_with("l1-stdlib-full-") {
        return 0.25;
    }
    if id.starts_with("tree-project-") {
        return if code_query { 1.85 } else { 1.15 };
    }
    if id.starts_with("pipeline-") {
        return if code_query { 1.5 } else { 0.7 };
    }
    if id.starts_with("doc-") {
        return 0.8;
    }
    if id.starts_with("subsystem-") {
        return 1.65;
    }
    if id.starts_with("strict-") {
        return 1.6;
    }
    if id.starts_with("mem-") {
        return 1.25;
    }
    match layer {
        1 => 1.15,
        2 => 1.2,
        3 => 1.55,
        4 => 1.4,
        _ => 1.0,
    }
}

fn count_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn seconds_f64(value: u64) -> f64 {
    f64::from(u32::try_from(value.min(u64::from(u32::MAX))).unwrap_or(u32::MAX))
}

fn recency_factor(hits: u32, stamp: u64, now: u64) -> f64 {
    let hit_boost = f64::mul_add(f64::from(hits).ln_1p(), 0.12, 1.0);
    if stamp == 0 {
        return hit_boost;
    }
    let age_days = seconds_f64(now.saturating_sub(stamp)) / 86_400.0;
    hit_boost * f64::mul_add(0.45, (-age_days / 180.0).exp(), 0.55)
}

fn is_ecode(term: &str) -> bool {
    let bytes = term.as_bytes();
    bytes.len() == 5 && bytes.starts_with(b"e0") && bytes.iter().skip(2).all(u8::is_ascii_digit)
}

fn source_direct(node: &NodeRef<'_>, needle: &str, terms: &[String]) -> bool {
    let body = node.body.to_lowercase();
    let title = node.title.to_lowercase();
    if needle.chars().count() >= 3 && (body.contains(needle) || title.contains(needle)) {
        return true;
    }
    terms.iter().any(|term| {
        if term.chars().count() < 3 {
            return false;
        }
        body.contains(&format!("fn {term}"))
            || body.contains(&format!("struct {term}"))
            || body.contains(&format!("enum {term}"))
            || body.contains(&format!("/{term}"))
            || body.contains(&format!("{term}."))
    })
}

struct QueryContext<'a> {
    needle: &'a str,
    terms: &'a [String],
    trigrams: &'a std::collections::HashSet<Trigram>,
    signals: &'a QuerySignals,
    now: u64,
}

fn weighted_score(
    node: &NodeRef<'_>,
    doc: &DocFields,
    idfs: &[(String, f64, f64)],
    avgdl: f64,
    context: &QueryContext<'_>,
) -> f64 {
    let needle = context.needle;
    let terms = context.terms;
    let code_query = context.signals.rust;
    let source = is_source_node(node.layer, node.id);
    let direct = !source || source_direct(node, needle, terms);
    let dl = count_f64(doc.body_len.max(1));
    let mut score = 0.0_f64;
    for (term, idf, weight) in idfs {
        let weighted = idf * weight;
        if let Some(tf) = doc.counts.get(term) {
            let tf_f = count_f64(*tf);
            let norm = tf_f * (K1 + 1.0) / K1.mul_add(B.mul_add(dl / avgdl, 1.0 - B), tf_f);
            score = f64::mul_add(weighted, norm, score);
            if is_ecode(term) {
                score = f64::mul_add(weighted, ECODE_BONUS, score);
            }
        }
        if doc.header.contains(term) {
            score = f64::mul_add(weighted, HEADER_WEIGHT, score);
        }
        if doc.tags.contains(term) {
            score = f64::mul_add(weighted, TAG_WEIGHT, score);
        }
    }
    let title = node.title.to_lowercase();
    let body = node.body.to_lowercase();
    if needle.chars().count() >= 3 && (title.contains(needle) || body.contains(needle)) {
        score += 2.0;
    }
    for token in &context.signals.tokens {
        let lower = token.to_lowercase();
        if lower.chars().count() >= 4 && !crate::text::is_stopword(&lower) {
            if title.contains(&lower) {
                score += 3.0;
            } else if code_query && body.contains(&lower) {
                score += 0.8;
            }
        }
    }
    if score > 0.0 || idfs.len() >= 2 {
        let semantic = cosine(context.trigrams, &doc.trigrams);
        if semantic >= 0.16 {
            score = semantic.mul_add(2.5, score);
        }
    }
    if score <= 0.0 {
        return 0.0;
    }
    if (node.layer == 3 || node.layer == 4) && !node.id.starts_with("doc-") {
        score += RULE_BONUS;
    }
    if node.id.starts_with("strict-")
        && idfs
            .iter()
            .any(|(term, _, _)| is_ecode(term) && doc.counts.contains_key(term))
    {
        score *= 1.5;
    }
    if source && !direct {
        score *= 0.2;
    }
    let base = score
        * layer_weight(node.layer, node.id, direct, code_query)
        * recency_factor(node.hits, node.stamp, context.now);
    boost(node.id, node.body, base, context.signals)
}

pub fn rank_nodes(view: &VaultRef<'_>, mask: &BitPlane, query: &str, now: u64) -> Vec<usize> {
    let weighted = weighted_active_terms(view, query);
    let term_list: Vec<String> = weighted.iter().map(|(term, _)| term.clone()).collect();
    let count = count_f64(mask.count().max(1));
    let all_docs = cached_docs(view);
    let docs: Vec<&DocFields> = all_docs
        .iter()
        .filter(|doc| mask.contains(doc.index))
        .collect();
    let total_length: usize = docs.iter().map(|doc| doc.body_len).sum();
    let avgdl = count_f64(total_length.max(1)) / count;
    let idfs: Vec<(String, f64, f64)> = weighted
        .iter()
        .map(|(term, weight)| {
            let df = count_f64(
                view.token_index
                    .get(term.as_str())
                    .map_or(0, |plane| plane.intersect(mask).count()),
            );
            let idf = ((count - df + 0.5) / (df + 0.5)).ln_1p();
            (term.clone(), idf, *weight)
        })
        .collect();
    let needle = query.trim().to_lowercase();
    let query_trigrams = trigrams(query);
    let query_signals = signals(query);
    let context = QueryContext {
        needle: &needle,
        terms: &term_list,
        trigrams: &query_trigrams,
        signals: &query_signals,
        now,
    };
    let mut scores: BTreeMap<usize, f64> = BTreeMap::new();
    for doc in &docs {
        let Some(node) = view.nodes.get(doc.index) else {
            continue;
        };
        let score = weighted_score(node, doc, &idfs, avgdl, &context);
        if score > 0.0 {
            scores.insert(doc.index, score);
        }
    }
    let mut seed_order: Vec<(usize, f64)> = scores
        .iter()
        .map(|(index, score)| (*index, *score))
        .collect();
    seed_order.sort_by(|left, right| {
        right
            .1
            .total_cmp(&left.1)
            .then_with(|| left.0.cmp(&right.0))
    });
    seed_order.truncate(MAX_SEEDS);
    let seeds: Vec<(usize, BitPlane, f64)> = seed_order
        .iter()
        .filter_map(|(index, weight)| {
            let doc = docs.iter().find(|doc| doc.index == *index)?;
            Some((*index, doc.plane.clone(), *weight))
        })
        .collect();
    let boosts = activation_map(&docs, view, &seeds);
    let mut ranked: Vec<(usize, u8, f64)> = Vec::new();
    for doc in &docs {
        let Some(node) = view.nodes.get(doc.index) else {
            continue;
        };
        let mut score = scores.get(&doc.index).copied().unwrap_or(0.0);
        if let Some(boost) = boosts.get(&doc.index)
            && score > 0.0
        {
            score += boost.min(ACTIVATION_CAP);
        }
        if score <= 0.0 {
            continue;
        }
        let layer = f64::from(node.layer.clamp(1, 7));
        let tier = if context.signals.rust
            && (node.id.starts_with("tree-project-") || node.id.starts_with("pipeline-"))
        {
            3
        } else {
            layer_tier(node.layer, node.id)
        };
        ranked.push((doc.index, tier, layer.mul_add(0.0001, score)));
    }
    ranked.sort_by(|left, right| {
        right
            .1
            .cmp(&left.1)
            .then_with(|| right.2.total_cmp(&left.2))
            .then_with(|| left.0.cmp(&right.0))
    });
    ranked.into_iter().map(|entry| entry.0).collect()
}

