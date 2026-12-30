use crate::vocab_tokens::{ClassCounts, TokenClass, TokenCodec};
use crate::{NeuroError, Result, usize_to_u32};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct VocabSelection {
    pub old_ids: Vec<usize>,
    pub old_to_new: Vec<Option<u32>>,
    pub new_tokens: Vec<String>,
    pub new_types: Vec<i32>,
    pub new_merges: Vec<String>,
    pub counts: ClassCounts,
    pub terminal_seeds: usize,
}

pub fn build_parents(tokens: &[String], merges: &[String]) -> Vec<Vec<(usize, usize)>> {
    let token_ids: BTreeMap<&str, usize> = tokens
        .iter()
        .enumerate()
        .map(|(index, token)| (token.as_str(), index))
        .collect();
    let mut parents = vec![Vec::new(); tokens.len()];
    for merge in merges {
        let Some((left, right)) = merge.split_once(' ') else {
            continue;
        };
        if right.contains(' ') {
            continue;
        }
        let Some(&left_id) = token_ids.get(left) else {
            continue;
        };
        let Some(&right_id) = token_ids.get(right) else {
            continue;
        };
        let result = format!("{left}{right}");
        if let Some(&result_id) = token_ids.get(result.as_str()) {
            parents[result_id].push((left_id, right_id));
        }
    }
    parents
}

fn closure(seed: &BTreeSet<usize>, parents: &[Vec<(usize, usize)>]) -> BTreeSet<usize> {
    let mut out = seed.clone();
    let mut stack: Vec<usize> = seed.iter().copied().collect();
    while let Some(index) = stack.pop() {
        if let Some(pairs) = parents.get(index) {
            for &(left, right) in pairs {
                if out.insert(left) {
                    stack.push(left);
                }
                if out.insert(right) {
                    stack.push(right);
                }
            }
        }
    }
    out
}

fn closure_with_letters(
    base: &BTreeSet<usize>,
    letters: &[usize],
    count: usize,
    parents: &[Vec<(usize, usize)>],
) -> BTreeSet<usize> {
    let mut seed = base.clone();
    seed.extend(letters.iter().take(count).copied());
    closure(&seed, parents)
}

fn terminal_seed_ids(
    codec: &TokenCodec,
    tokens: &[String],
    classes: &[TokenClass],
    terminal_text: &str,
) -> BTreeSet<usize> {
    let mut seeds = BTreeSet::new();
    for (index, token) in tokens.iter().enumerate() {
        if !matches!(
            classes[index],
            TokenClass::AsciiLetter | TokenClass::Cyrillic
        ) {
            continue;
        }
        if let Some(text) = codec.decoded_text(token)
            && text.chars().count() >= 2
            && terminal_text.contains(&text)
        {
            seeds.insert(index);
        }
    }
    seeds
}

fn count_classes(classes: &[TokenClass], ids: &[usize]) -> ClassCounts {
    let mut counts = ClassCounts::default();
    for &index in ids {
        match classes[index] {
            TokenClass::BaseByte => counts.base += 1,
            TokenClass::Special => counts.special += 1,
            TokenClass::Cyrillic => counts.cyrillic += 1,
            TokenClass::AsciiCode => counts.ascii_code += 1,
            TokenClass::AsciiLetter => counts.ascii_letter += 1,
            TokenClass::Raw => counts.raw += 1,
            TokenClass::Pad | TokenClass::Other => counts.other += 1,
        }
    }
    counts
}

fn filter_merges(merges: &[String], new_tokens: &[String]) -> Vec<String> {
    let kept: BTreeSet<&str> = new_tokens.iter().map(String::as_str).collect();
    merges
        .iter()
        .filter(|merge| {
            let Some((left, right)) = merge.split_once(' ') else {
                return false;
            };
            if right.contains(' ') {
                return false;
            }
            let result = format!("{left}{right}");
            kept.contains(left) && kept.contains(right) && kept.contains(result.as_str())
        })
        .cloned()
        .collect()
}

pub fn select_vocab(
    tokens: &[String],
    token_types: &[i32],
    merges: &[String],
    terminal_text: &str,
    target: usize,
) -> Result<VocabSelection> {
    if tokens.len() != token_types.len() {
        return Err(NeuroError::Format(
            "token and token_type lengths differ".to_owned(),
        ));
    }
    let codec = TokenCodec::new();
    let classes: Vec<TokenClass> = tokens
        .iter()
        .enumerate()
        .map(|(index, token)| codec.classify(index, token, token_types[index]))
        .collect();
    let parents = build_parents(tokens, merges);
    let seeds = terminal_seed_ids(&codec, tokens, &classes, terminal_text);
    let mut base_seed = BTreeSet::new();
    let mut letters = Vec::new();
    for (index, class) in classes.iter().enumerate() {
        match class {
            TokenClass::BaseByte
            | TokenClass::Special
            | TokenClass::Cyrillic
            | TokenClass::AsciiCode => {
                base_seed.insert(index);
            }
            TokenClass::AsciiLetter => letters.push(index),
            TokenClass::Pad | TokenClass::Raw | TokenClass::Other => {}
        }
    }
    base_seed.extend(seeds.iter().copied());
    let base_closure = closure(&base_seed, &parents);
    let mut lo = 0_usize;
    let mut hi = letters.len();
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        let candidate = closure_with_letters(&base_closure, &letters, mid, &parents);
        if candidate.len() <= target {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let selected = if lo == 0 && base_closure.len() > target {
        base_closure
    } else {
        closure_with_letters(&base_closure, &letters, lo, &parents)
    };
    let old_ids: Vec<usize> = selected.into_iter().collect();
    let mut old_to_new = vec![None; tokens.len()];
    for (new_id, &old_id) in old_ids.iter().enumerate() {
        old_to_new[old_id] = Some(usize_to_u32(new_id));
    }
    let new_tokens: Vec<String> = old_ids.iter().map(|&id| tokens[id].clone()).collect();
    let new_types: Vec<i32> = old_ids.iter().map(|&id| token_types[id]).collect();
    let new_merges = filter_merges(merges, &new_tokens);
    let counts = count_classes(&classes, &old_ids);
    Ok(VocabSelection {
        old_ids,
        old_to_new,
        new_tokens,
        new_types,
        new_merges,
        counts,
        terminal_seeds: seeds.len(),
    })
}
