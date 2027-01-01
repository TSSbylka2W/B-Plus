use crate::vocab_tokens::TokenCodec;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

const NO_NODE: usize = usize::MAX;

pub struct BpeTokenizer {
    vocab: Vec<String>,
    ids: HashMap<String, u32>,
    pairs: HashMap<(u32, u32), (usize, u32)>,
    byte_ids: [Option<u32>; 256],
    specials: Vec<(String, u32)>,
}

fn build_byte_chars() -> [char; 256] {
    let mut table = ['\0'; 256];
    let mut next = 256_u32;
    for byte in 0_u16..=255 {
        let direct = (33..=126).contains(&byte)
            || (161..=172).contains(&byte)
            || (174..=255).contains(&byte);
        let code = if direct {
            u32::from(byte)
        } else {
            let assigned = next;
            next += 1;
            assigned
        };
        if let Some(slot) = table.get_mut(usize::from(byte)) {
            *slot = char::from_u32(code).unwrap_or('\0');
        }
    }
    table
}

fn build_byte_ids(byte_chars: &[char; 256], ids: &HashMap<String, u32>) -> [Option<u32>; 256] {
    let mut table = [None; 256];
    for (byte, ch) in byte_chars.iter().enumerate() {
        let mut buffer = [0_u8; 4];
        let text = ch.encode_utf8(&mut buffer);
        if let (Some(id), Some(slot)) = (ids.get(text), table.get_mut(byte)) {
            *slot = Some(*id);
        }
    }
    table
}

fn parse_pairs(ids: &HashMap<String, u32>, merges: &[String]) -> HashMap<(u32, u32), (usize, u32)> {
    let mut pairs = HashMap::with_capacity(merges.len());
    for (rank, merge) in merges.iter().enumerate() {
        let Some((left, right)) = merge.split_once(' ') else {
            continue;
        };
        let (Some(first_id), Some(second_id)) = (ids.get(left), ids.get(right)) else {
            continue;
        };
        let joined = format!("{left}{right}");
        let Some(&merged_id) = ids.get(joined.as_str()) else {
            continue;
        };
        pairs.insert((*first_id, *second_id), (rank, merged_id));
    }
    pairs
}

impl BpeTokenizer {
    pub fn new(vocab: Vec<String>, merges: &[String]) -> Self {
        let mut ids = HashMap::with_capacity(vocab.len());
        let mut specials = Vec::new();
        for (index, token) in vocab.iter().enumerate() {
            if let Ok(id) = u32::try_from(index) {
                ids.insert(token.clone(), id);
                if token.starts_with("<|") && token.ends_with("|>") {
                    specials.push((token.clone(), id));
                }
            }
        }
        specials.sort_by_key(|item| Reverse(item.0.len()));
        let byte_chars = build_byte_chars();
        let byte_ids = build_byte_ids(&byte_chars, &ids);
        let pairs = parse_pairs(&ids, merges);
        Self {
            vocab,
            ids,
            pairs,
            byte_ids,
            specials,
        }
    }

    pub fn vocab(&self) -> &[String] {
        &self.vocab
    }

    fn encode_plain(&self, text: &str, out: &mut Vec<u32>) {
        let mut tokens: Vec<u32> = Vec::with_capacity(text.len());
        for byte in text.as_bytes() {
            if let Some(id) = self.byte_ids.get(usize::from(*byte)).copied().flatten() {
                tokens.push(id);
            }
        }
        let count = tokens.len();
        if count == 0 {
            return;
        }
        let mut prev: Vec<usize> = (0..count)
            .map(|index| if index == 0 { NO_NODE } else { index - 1 })
            .collect();
        let mut next: Vec<usize> = (0..count)
            .map(|index| {
                if index + 1 == count {
                    NO_NODE
                } else {
                    index + 1
                }
            })
            .collect();
        let mut alive = vec![true; count];
        let mut heap: BinaryHeap<Reverse<(usize, usize)>> = BinaryHeap::new();
        for index in 0..count.saturating_sub(1) {
            if let Some((rank, _)) = self.pairs.get(&(tokens[index], tokens[index + 1])) {
                heap.push(Reverse((*rank, index)));
            }
        }
        while let Some(Reverse((rank, left))) = heap.pop() {
            if !alive[left] {
                continue;
            }
            let right = next[left];
            if right == NO_NODE || !alive[right] {
                continue;
            }
            let Some(&(current, merged)) = self.pairs.get(&(tokens[left], tokens[right])) else {
                continue;
            };
            if current != rank {
                continue;
            }
            tokens[left] = merged;
            alive[right] = false;
            let after = next[right];
            next[left] = after;
            if after != NO_NODE {
                prev[after] = left;
            }
            let before = prev[left];
            if before != NO_NODE
                && let Some((before_rank, _)) = self.pairs.get(&(tokens[before], tokens[left]))
            {
                heap.push(Reverse((*before_rank, before)));
            }
            if after != NO_NODE
                && let Some((after_rank, _)) = self.pairs.get(&(tokens[left], tokens[after]))
            {
                heap.push(Reverse((*after_rank, left)));
            }
        }
        let mut cursor = 0_usize;
        while cursor != NO_NODE {
            if alive[cursor] {
                out.push(tokens[cursor]);
            }
            cursor = next[cursor];
        }
    }

    pub fn encode(&self, text: &str) -> Vec<u32> {
        let mut out = Vec::new();
        let mut position = 0_usize;
        let mut plain_start = 0_usize;
        while position < text.len() {
            let rest = text.get(position..).unwrap_or_default();
            let matched = self
                .specials
                .iter()
                .find(|(token, _)| rest.starts_with(token.as_str()));
            if let Some((token, id)) = matched {
                if position > plain_start
                    && let Some(plain) = text.get(plain_start..position)
                {
                    self.encode_plain(plain, &mut out);
                }
                out.push(*id);
                position = position.saturating_add(token.len());
                plain_start = position;
            } else {
                let step = rest.chars().next().map_or(1, char::len_utf8);
                position = position.saturating_add(step);
            }
        }
        if plain_start < text.len()
            && let Some(plain) = text.get(plain_start..)
        {
            self.encode_plain(plain, &mut out);
        }
        out
    }
}

pub fn decode_tokens(vocab: &[String], codec: &TokenCodec, ids: &[u32]) -> String {
    let mut bytes = Vec::new();
    for id in ids {
        let Some(token) = vocab.get(*id as usize) else {
            continue;
        };
        if let Some(raw) = codec.raw_bytes(token) {
            bytes.extend_from_slice(&raw);
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
