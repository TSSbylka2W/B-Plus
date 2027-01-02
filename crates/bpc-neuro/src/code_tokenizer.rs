use crate::code_tokenizer_atoms::{CODE_ATOMS, COMMON_IDENTS, ENGINEERING_WORDS};
use crate::seeds::{EC_CODES, KEYWORDS, OPERATORS, SPECIALS, TYPES, single_chars};
use crate::{u32_to_usize, usize_to_u32};
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const CODE_VOCAB_SIZE: usize = 4096;
const ATOMIC_LIMIT: usize = CODE_VOCAB_SIZE - 256;
pub const ERR_ID: u32 = 4;

#[derive(Clone)]
pub struct CodeTokenizer {
    pub(crate) pieces: Vec<String>,
    pub(crate) bytes: Vec<Vec<u8>>,
    pub(crate) atomic: Vec<bool>,
    token_ids: BTreeMap<String, u32>,
    by_first: BTreeMap<u8, Vec<u32>>,
    byte_ids: [u32; 256],
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn boundary_ok(piece: &[u8], prev: Option<u8>, next: Option<u8>) -> bool {
    let first = piece.first().copied().unwrap_or(0);
    let last = piece.last().copied().unwrap_or(0);
    let prev_ok = !is_ident(first) || !prev.is_some_and(is_ident);
    let next_ok = !is_ident(last) || !next.is_some_and(is_ident);
    prev_ok && next_ok
}

fn push_atomic(
    pieces: &mut Vec<String>,
    bytes: &mut Vec<Vec<u8>>,
    atomic: &mut Vec<bool>,
    ids: &mut BTreeMap<String, u32>,
    piece: &str,
) {
    if piece.is_empty() || ids.contains_key(piece) || pieces.len() >= ATOMIC_LIMIT {
        return;
    }
    let id = usize_to_u32(pieces.len());
    ids.insert(piece.to_owned(), id);
    pieces.push(piece.to_owned());
    bytes.push(piece.as_bytes().to_vec());
    atomic.push(true);
}

fn push_byte_token(bytes: &mut Vec<Vec<u8>>, atomic: &mut Vec<bool>, byte: u8) -> u32 {
    let id = usize_to_u32(bytes.len());
    bytes.push(vec![byte]);
    atomic.push(false);
    id
}

fn build_by_first(bytes: &[Vec<u8>], atomic: &[bool]) -> BTreeMap<u8, Vec<u32>> {
    let mut by_first: BTreeMap<u8, Vec<u32>> = BTreeMap::new();
    for (id, value) in bytes.iter().enumerate() {
        if !atomic.get(id).copied().unwrap_or(false) {
            continue;
        }
        if let Some(&first) = value.first() {
            by_first.entry(first).or_default().push(usize_to_u32(id));
        }
    }
    for list in by_first.values_mut() {
        list.sort_by(|left, right| {
            let left_bytes = bytes
                .get(u32_to_usize(*left))
                .map_or(&[][..], Vec::as_slice);
            let right_bytes = bytes
                .get(u32_to_usize(*right))
                .map_or(&[][..], Vec::as_slice);
            right_bytes
                .len()
                .cmp(&left_bytes.len())
                .then_with(|| left.cmp(right))
        });
    }
    by_first
}

impl CodeTokenizer {
    pub fn new() -> Self {
        let mut pieces = Vec::with_capacity(CODE_VOCAB_SIZE);
        let mut bytes = Vec::with_capacity(CODE_VOCAB_SIZE);
        let mut atomic = Vec::with_capacity(CODE_VOCAB_SIZE);
        let mut ids = BTreeMap::new();
        for piece in SPECIALS {
            push_atomic(&mut pieces, &mut bytes, &mut atomic, &mut ids, piece);
        }
        for piece in KEYWORDS {
            push_atomic(&mut pieces, &mut bytes, &mut atomic, &mut ids, piece);
        }
        for piece in TYPES {
            push_atomic(&mut pieces, &mut bytes, &mut atomic, &mut ids, piece);
        }
        for piece in EC_CODES.split_whitespace() {
            push_atomic(&mut pieces, &mut bytes, &mut atomic, &mut ids, piece);
        }
        for piece in OPERATORS {
            push_atomic(&mut pieces, &mut bytes, &mut atomic, &mut ids, piece);
        }
        for piece in ENGINEERING_WORDS {
            push_atomic(&mut pieces, &mut bytes, &mut atomic, &mut ids, piece);
        }
        for piece in CODE_ATOMS {
            push_atomic(&mut pieces, &mut bytes, &mut atomic, &mut ids, piece);
        }
        for piece in COMMON_IDENTS {
            push_atomic(&mut pieces, &mut bytes, &mut atomic, &mut ids, piece);
        }
        for piece in single_chars() {
            push_atomic(&mut pieces, &mut bytes, &mut atomic, &mut ids, &piece);
        }
        for piece in include_str!("vocab_extra.txt").split_whitespace() {
            push_atomic(&mut pieces, &mut bytes, &mut atomic, &mut ids, piece);
        }
        let mut byte_ids = [0_u32; 256];
        for byte in 0_u16..=255 {
            let value = u8::try_from(byte).unwrap_or(0);
            let direct = if value.is_ascii() {
                ids.get(&char::from(value).to_string()).copied()
            } else {
                None
            };
            if let Some(id) = direct {
                byte_ids[usize::from(value)] = id;
            } else {
                let id = push_byte_token(&mut bytes, &mut atomic, value);
                let piece = format!("<byte_{value:02x}>");
                pieces.push(piece);
                byte_ids[usize::from(value)] = id;
            }
        }
        while pieces.len() < CODE_VOCAB_SIZE {
            let index = pieces.len();
            let piece = format!("<unused_{index}>");
            let id = usize_to_u32(pieces.len());
            ids.insert(piece.clone(), id);
            pieces.push(piece);
            bytes.push(Vec::new());
            atomic.push(false);
        }
        let by_first = build_by_first(&bytes, &atomic);
        Self {
            pieces,
            bytes,
            atomic,
            token_ids: ids,
            by_first,
            byte_ids,
        }
    }

    pub(crate) fn from_parts(byte_values: Vec<Vec<u8>>, atomic_flags: Vec<bool>) -> Self {
        let pieces: Vec<String> = byte_values
            .iter()
            .map(|value| {
                std::str::from_utf8(value).map_or_else(
                    |_| {
                        value.first().map_or_else(
                            || "<byte_00>".to_owned(),
                            |byte| format!("<byte_{byte:02x}>"),
                        )
                    },
                    str::to_owned,
                )
            })
            .collect();
        let mut ids = BTreeMap::new();
        for (index, piece) in pieces.iter().enumerate() {
            if atomic_flags.get(index).copied().unwrap_or(false) {
                ids.insert(piece.clone(), usize_to_u32(index));
            }
        }
        let mut byte_ids = [0_u32; 256];
        for (index, value) in byte_values.iter().enumerate() {
            if value.len() == 1
                && let Some(&byte) = value.first()
                && (!atomic_flags.get(index).copied().unwrap_or(false) || byte.is_ascii())
            {
                byte_ids[usize::from(byte)] = usize_to_u32(index);
            }
        }
        for byte in 0_u8..=127 {
            if let Some(&id) = ids.get(&char::from(byte).to_string()) {
                byte_ids[usize::from(byte)] = id;
            }
        }
        let by_first = build_by_first(&byte_values, &atomic_flags);
        Self {
            pieces,
            bytes: byte_values,
            atomic: atomic_flags,
            token_ids: ids,
            by_first,
            byte_ids,
        }
    }

    pub fn seeded() -> Self {
        static CACHED: OnceLock<CodeTokenizer> = OnceLock::new();
        CACHED.get_or_init(Self::new).clone()
    }

    pub fn train_from_sources(_sources: &[String]) -> Self {
        Self::new()
    }

    pub fn train_from_paths(_paths: &[std::path::PathBuf]) -> Self {
        Self::new()
    }

    pub fn len(&self) -> usize {
        self.pieces.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    pub fn token_str(&self, id: u32) -> Option<&str> {
        let value = self.bytes.get(u32_to_usize(id))?;
        std::str::from_utf8(value).ok()
    }

    pub fn token_id(&self, piece: &str) -> Option<u32> {
        self.token_ids.get(piece).copied()
    }

    pub fn special_id(&self, piece: &str) -> Option<u32> {
        self.token_id(piece)
    }

    pub fn is_atomic(&self, id: u32) -> bool {
        self.atomic.get(u32_to_usize(id)).copied().unwrap_or(false)
    }

    pub fn encode(&self, text: &str) -> Vec<u32> {
        let data = text.as_bytes();
        let mut out = Vec::new();
        let mut position = 0_usize;
        while position < data.len() {
            let Some(&first) = data.get(position) else {
                break;
            };
            let prev = position
                .checked_sub(1)
                .and_then(|index| data.get(index).copied());
            let mut matched: Option<(u32, usize)> = None;
            if let Some(candidates) = self.by_first.get(&first) {
                for &id in candidates {
                    let Some(piece) = self.bytes.get(u32_to_usize(id)).map(Vec::as_slice) else {
                        continue;
                    };
                    let end = position.saturating_add(piece.len());
                    if piece.is_empty() || end > data.len() {
                        continue;
                    }
                    if data.get(position..end) != Some(piece) {
                        continue;
                    }
                    let next = data.get(end).copied();
                    if boundary_ok(piece, prev, next) {
                        matched = Some((id, piece.len()));
                        break;
                    }
                }
            }
            if let Some((id, length)) = matched {
                out.push(id);
                position = position.saturating_add(length);
            } else if let Some((id, length)) =
                crate::code_tokenizer_norm::normalized_token(self, data, position)
            {
                out.push(id);
                position = position.saturating_add(length);
            } else {
                out.push(self.byte_ids[usize::from(first)]);
                position = position.saturating_add(1);
            }
        }
        out
    }

    pub fn decode(&self, ids: &[u32]) -> String {
        let mut out = Vec::new();
        for &id in ids {
            let index = u32_to_usize(id);
            if index < SPECIALS.len() {
                continue;
            }
            if let Some(value) = self.bytes.get(index) {
                out.extend_from_slice(value);
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }
}

impl Default for CodeTokenizer {
    fn default() -> Self {
        Self::new()
    }
}
