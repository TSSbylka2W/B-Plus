use crate::tokenizer::{Tokenizer, VOCAB_SIZE};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

struct Chunk {
    ids: Vec<u32>,
    freq: u64,
}

fn collect_pairs(ids: &[u32]) -> Vec<(u32, u32)> {
    let mut out = Vec::with_capacity(ids.len().saturating_sub(1));
    for window in ids.windows(2) {
        if let (Some(&left), Some(&right)) = (window.first(), window.get(1)) {
            out.push((left, right));
        }
    }
    out
}

fn merge_pair(ids: &mut Vec<u32>, pair: (u32, u32), merged: u32) {
    let mut out = Vec::with_capacity(ids.len());
    let mut index = 0_usize;
    while index < ids.len() {
        let left = ids.get(index).copied();
        let right = ids.get(index.saturating_add(1)).copied();
        if left == Some(pair.0) && right == Some(pair.1) {
            out.push(merged);
            index = index.saturating_add(2);
        } else {
            if let Some(value) = left {
                out.push(value);
            }
            index = index.saturating_add(1);
        }
    }
    *ids = out;
}

fn collect_chunks(tokenizer: &Tokenizer, sources: &[String]) -> Vec<Chunk> {
    let mut frequencies: BTreeMap<String, u64> = BTreeMap::new();
    for source in sources {
        let mut cursor = 0_usize;
        while cursor < source.len() {
            let Some(rest) = source.get(cursor..) else {
                break;
            };
            let length = tokenizer.next_chunk_len(rest);
            if length == 0 {
                break;
            }
            if let Some(piece) = rest.get(..length) {
                *frequencies.entry(piece.to_owned()).or_insert(0) += 1;
            }
            cursor = cursor.saturating_add(length);
        }
    }
    frequencies
        .into_iter()
        .filter_map(|(text, freq)| {
            let ids = tokenizer.chunk_initial_ids(&text);
            (!ids.is_empty()).then_some(Chunk { ids, freq })
        })
        .collect()
}

fn apply_delta(
    pair_counts: &mut BTreeMap<(u32, u32), u64>,
    pair_chunks: &mut BTreeMap<(u32, u32), BTreeSet<usize>>,
    heap: &mut BinaryHeap<(u64, Reverse<(u32, u32)>)>,
    pair: (u32, u32),
    chunk_index: usize,
    freq: u64,
    add: bool,
) {
    if add {
        let count = pair_counts.entry(pair).or_insert(0);
        *count = count.saturating_add(freq);
        heap.push((*count, Reverse(pair)));
        pair_chunks.entry(pair).or_default().insert(chunk_index);
        return;
    }
    let updated = pair_counts.get_mut(&pair).map(|count| {
        *count = count.saturating_sub(freq);
        *count
    });
    if let Some(set) = pair_chunks.get_mut(&pair) {
        set.remove(&chunk_index);
    }
    match updated {
        Some(0) => {
            pair_counts.remove(&pair);
        }
        Some(count) => heap.push((count, Reverse(pair))),
        None => {}
    }
}

pub fn train(tokenizer: &mut Tokenizer, sources: &[String]) {
    let mut chunks = collect_chunks(tokenizer, sources);
    if chunks.is_empty() {
        return;
    }
    let mut pair_counts: BTreeMap<(u32, u32), u64> = BTreeMap::new();
    let mut pair_chunks: BTreeMap<(u32, u32), BTreeSet<usize>> = BTreeMap::new();
    let mut heap: BinaryHeap<(u64, Reverse<(u32, u32)>)> = BinaryHeap::new();
    for (index, chunk) in chunks.iter().enumerate() {
        for pair in collect_pairs(&chunk.ids) {
            let count = pair_counts.entry(pair).or_insert(0);
            *count = count.saturating_add(chunk.freq);
            pair_chunks.entry(pair).or_default().insert(index);
        }
    }
    for (pair, count) in &pair_counts {
        heap.push((*count, Reverse(*pair)));
    }
    while tokenizer.len() < VOCAB_SIZE {
        let Some((count, Reverse(pair))) = heap.pop() else {
            break;
        };
        if count == 0 || pair_counts.get(&pair).copied().unwrap_or(0) != count {
            continue;
        }
        let piece = format!(
            "{}{}",
            tokenizer.token_str(pair.0).unwrap_or(""),
            tokenizer.token_str(pair.1).unwrap_or("")
        );
        let merged = tokenizer.add_merged_token(piece);
        let rank = tokenizer.merges.len();
        tokenizer.merges.push((pair.0, pair.1, merged));
        tokenizer.merge_ranks.insert(pair, (rank, merged));
        let affected = pair_chunks.remove(&pair).unwrap_or_default();
        for chunk_index in affected {
            let Some(chunk) = chunks.get_mut(chunk_index) else {
                continue;
            };
            let old_pairs = collect_pairs(&chunk.ids);
            for old_pair in &old_pairs {
                apply_delta(
                    &mut pair_counts,
                    &mut pair_chunks,
                    &mut heap,
                    *old_pair,
                    chunk_index,
                    chunk.freq,
                    false,
                );
            }
            merge_pair(&mut chunk.ids, pair, merged);
            let new_pairs = collect_pairs(&chunk.ids);
            for new_pair in &new_pairs {
                apply_delta(
                    &mut pair_counts,
                    &mut pair_chunks,
                    &mut heap,
                    *new_pair,
                    chunk_index,
                    chunk.freq,
                    true,
                );
            }
        }
    }
}
