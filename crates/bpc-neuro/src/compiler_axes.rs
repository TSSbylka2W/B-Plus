use crate::gpu_snn_types::{AXES, BRAID_WORDS, WORDS_PER_AXIS};
use crate::usize_to_u32;

pub const AXIS_SYNTAX_DEPTH: usize = 0;
pub const AXIS_EXPECTED_TYPE: usize = 1;
pub const AXIS_INTERVAL: usize = 2;
pub const AXIS_OWNERSHIP: usize = 3;
pub const AXIS_STRICT_RULES: usize = 4;
pub const AXIS_VAULT: usize = 5;
pub const AXIS_CONTRACT: usize = 6;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompilerAxes {
    pub words: [[u32; WORDS_PER_AXIS]; AXES],
    pub depth: i32,
    pub expected_type: String,
    pub interval_min: i64,
    pub interval_max: i64,
    pub known_mask: u64,
    pub ownership_seen: bool,
    pub strict_errors: usize,
    pub contract_tokens: usize,
}

fn mix_word(seed: u32, value: u32) -> u32 {
    let mut hash = seed ^ value.wrapping_mul(0x9e37_79b9);
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x7feb_352d);
    hash ^ (hash >> 13)
}

fn set_axis(braid: &mut [[u32; WORDS_PER_AXIS]; AXES], lane: usize, slot: usize, value: u32) {
    if let Some(row) = braid.get_mut(lane)
        && let Some(cell) = row.get_mut(slot % WORDS_PER_AXIS)
    {
        *cell = cell.saturating_add(value).rotate_left(1);
    }
}

fn rotate_axis(braid: &mut [[u32; WORDS_PER_AXIS]; AXES], lane: usize) {
    if let Some(row) = braid.get_mut(lane) {
        for slot in 0..row.len() {
            let next = row.get((slot + 1) % row.len()).copied().unwrap_or(0);
            row[slot] = row[slot].rotate_left(3) ^ next;
        }
    }
}

impl CompilerAxes {
    pub fn new(expected_type: &str) -> Self {
        Self {
            words: [[0_u32; WORDS_PER_AXIS]; AXES],
            depth: 0,
            expected_type: expected_type.to_owned(),
            interval_min: 0,
            interval_max: 0,
            known_mask: 0,
            ownership_seen: false,
            strict_errors: 0,
            contract_tokens: 0,
        }
    }

    pub fn from_signature(signature: &str, task: &str) -> Self {
        let return_type = expected_return_type(signature);
        let mut axes = Self::new(&return_type);
        for (index, token) in signature.split_whitespace().enumerate() {
            axes.observe_text(token, usize_to_u32(index));
        }
        for (index, token) in task.split_whitespace().enumerate() {
            let slot = 8 + index % 16;
            set_axis(
                &mut axes.words,
                AXIS_CONTRACT,
                slot,
                mix_word(0x51ed, hash_text(token)),
            );
            axes.contract_tokens = axes.contract_tokens.saturating_add(1);
        }
        axes
    }

    pub fn seed_vault(&mut self, context: &str) {
        for (index, token) in context.split_whitespace().take(128).enumerate() {
            set_axis(
                &mut self.words,
                AXIS_VAULT,
                index,
                mix_word(0x7d, hash_text(token)),
            );
        }
    }

    pub fn observe_text(&mut self, piece: &str, token: u32) {
        let trimmed = piece.trim();
        if trimmed.is_empty() {
            return;
        }
        let depth_delta = match trimmed {
            "{" | "(" | "[" => 1_i32,
            "}" | ")" | "]" => -1_i32,
            _ => 0_i32,
        };
        if depth_delta != 0 {
            self.depth = self.depth.saturating_add(depth_delta);
        }
        let depth_slot = usize::try_from(self.depth.max(0)).unwrap_or(0);
        set_axis(
            &mut self.words,
            AXIS_SYNTAX_DEPTH,
            depth_slot,
            mix_word(0x11, token ^ (self.depth.unsigned_abs())),
        );
        rotate_axis(&mut self.words, AXIS_SYNTAX_DEPTH);
        self.observe_type(trimmed, token);
        self.observe_interval(trimmed, token);
        self.observe_ownership(trimmed, token);
        self.observe_strict(trimmed, token);
        if trimmed == "fn" || trimmed.starts_with("fn ") || trimmed.starts_with("pub fn ") {
            self.contract_tokens = self.contract_tokens.saturating_add(1);
        }
        set_axis(
            &mut self.words,
            AXIS_CONTRACT,
            self.contract_tokens % WORDS_PER_AXIS,
            mix_word(0x66, hash_text(trimmed)),
        );
    }

    fn observe_type(&mut self, piece: &str, token: u32) {
        let known = matches!(
            piece,
            "i8" | "i16"
                | "i32"
                | "i64"
                | "u8"
                | "u16"
                | "u32"
                | "u64"
                | "f32"
                | "f64"
                | "bool"
                | "string"
                | "Global"
                | "*u8"
                | "&str"
        );
        if !known && !self.expected_type.is_empty() && piece == self.expected_type {
            set_axis(
                &mut self.words,
                AXIS_EXPECTED_TYPE,
                0,
                mix_word(0x33, token),
            );
        }
        if known {
            let slot = usize::try_from(token % 8).unwrap_or(0);
            set_axis(
                &mut self.words,
                AXIS_EXPECTED_TYPE,
                slot,
                mix_word(0x22, hash_text(piece)),
            );
        }
    }

    fn observe_interval(&mut self, piece: &str, token: u32) {
        if let Ok(value) = piece.parse::<i64>() {
            if value < self.interval_min {
                self.interval_min = value;
            }
            if value > self.interval_max {
                self.interval_max = value;
            }
            let packed = u64::from_ne_bytes(value.to_ne_bytes());
            self.known_mask = self.known_mask.rotate_left(7) ^ packed;
            set_axis(
                &mut self.words,
                AXIS_INTERVAL,
                usize::try_from(token % 8).unwrap_or(0),
                u32::try_from(packed).unwrap_or(0),
            );
            set_axis(
                &mut self.words,
                AXIS_INTERVAL,
                usize::try_from((token + 1) % 8).unwrap_or(0),
                u32::try_from(packed >> 32).unwrap_or(0),
            );
        } else if piece.contains('+') || piece.contains('-') || piece.contains('*') {
            rotate_axis(&mut self.words, AXIS_INTERVAL);
            self.known_mask = self.known_mask.rotate_left(1);
        }
    }

    fn observe_ownership(&mut self, piece: &str, token: u32) {
        let owned = piece.contains("Global")
            || piece.contains('*')
            || piece.contains("&mut")
            || piece.contains("init_alloc");
        if owned {
            self.ownership_seen = true;
            set_axis(&mut self.words, AXIS_OWNERSHIP, 0, mix_word(0x44, token));
        }
    }

    fn observe_strict(&mut self, piece: &str, token: u32) {
        let mut parts = piece.split('_');
        if let Some(first) = parts.next()
            && first == "E0"
            && piece.len() == 5
        {
            self.strict_errors = self.strict_errors.saturating_add(1);
        }
        set_axis(
            &mut self.words,
            AXIS_STRICT_RULES,
            usize::try_from(token % 8).unwrap_or(0),
            mix_word(0x55, hash_text(piece)),
        );
    }

    pub fn absorb_token(&mut self, piece: &str, token: u32) {
        self.observe_text(piece, token);
    }

    pub fn axis_readout(&self, axis: usize, query_token: u32) -> u32 {
        let Some(row) = self.words.get(axis) else {
            return 0;
        };
        let mut total = 0_u32;
        for (slot, &word) in row.iter().enumerate() {
            let mixed = mix_word(query_token ^ usize_to_u32(slot), word);
            total = total.wrapping_add(mixed.rotate_left(usize_to_u32(slot % 31)));
        }
        total
    }

    pub fn pack_braid(&self) -> [[u32; WORDS_PER_AXIS]; AXES] {
        let mut out = self.words;
        for (axis, row) in out.iter_mut().enumerate() {
            let readout = self.axis_readout(axis, usize_to_u32(axis));
            if let Some(last) = row.last_mut() {
                *last ^= readout;
            }
        }
        out
    }

    pub fn flat_braid(&self) -> Vec<u32> {
        let braid = self.pack_braid();
        let mut out = Vec::with_capacity(BRAID_WORDS);
        for row in braid {
            out.extend_from_slice(&row);
        }
        out
    }
}

pub fn hash_text(text: &str) -> u32 {
    let mut hash = 0x811c_9dc5_u32;
    for byte in text.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

pub fn expected_return_type(signature: &str) -> String {
    let Some(pos) = signature.find("->") else {
        return String::new();
    };
    signature
        .get(pos.saturating_add(2)..)
        .unwrap_or("")
        .split(['{', ';', '\n'])
        .next()
        .unwrap_or("")
        .trim()
        .to_owned()
}
