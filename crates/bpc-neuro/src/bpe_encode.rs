use crate::vocab_tokens::TokenCodec;
use std::collections::HashMap;

pub struct BpeTokenizer {
    vocab: Vec<String>,
    ids: HashMap<String, u32>,
    ranks: HashMap<(String, String), usize>,
    byte_chars: [char; 256],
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

fn parse_merges(merges: &[String]) -> HashMap<(String, String), usize> {
    let mut ranks = HashMap::with_capacity(merges.len());
    for (rank, merge) in merges.iter().enumerate() {
        if let Some((left, right)) = merge.split_once(' ') {
            ranks.insert((left.to_owned(), right.to_owned()), rank);
        }
    }
    ranks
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
        specials.sort_by_key(|item| std::cmp::Reverse(item.0.len()));
        Self {
            vocab,
            ids,
            ranks: parse_merges(merges),
            byte_chars: build_byte_chars(),
            specials,
        }
    }

    pub fn vocab(&self) -> &[String] {
        &self.vocab
    }

    fn encode_plain(&self, text: &str, out: &mut Vec<u32>) {
        let mut pieces: Vec<String> = text
            .as_bytes()
            .iter()
            .map(|byte| {
                self.byte_chars
                    .get(usize::from(*byte))
                    .copied()
                    .unwrap_or('\0')
                    .to_string()
            })
            .collect();
        while pieces.len() >= 2 {
            let mut best: Option<(usize, usize)> = None;
            for index in 0..pieces.len() - 1 {
                let pair = (pieces[index].clone(), pieces[index + 1].clone());
                if let Some(rank) = self.ranks.get(&pair)
                    && best.is_none_or(|(_, best_rank)| *rank < best_rank)
                {
                    best = Some((index, *rank));
                }
            }
            let Some((index, _)) = best else {
                break;
            };
            let left = pieces[index].clone();
            let right = pieces[index + 1].clone();
            let merged = format!("{left}{right}");
            pieces.splice(index..=index + 1, [merged]);
            while let Some(position) = pieces
                .windows(2)
                .position(|window| window[0] == left && window[1] == right)
            {
                let merged = format!("{left}{right}");
                pieces.splice(position..=position + 1, [merged]);
            }
        }
        for piece in pieces {
            if let Some(id) = self.ids.get(&piece) {
                out.push(*id);
            }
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
