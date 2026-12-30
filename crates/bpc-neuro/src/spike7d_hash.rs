use crate::spike7d::{AXES, SpikeState7D};
use crate::usize_to_u64;

fn fnv1a(seed: u64, bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ seed;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn mix64(mut value: u64) -> u64 {
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn insert_hash_bits(state: &mut SpikeState7D, axis: usize, seed: u64, bytes: &[u8]) {
    for slot in 0..4_usize {
        let digest = mix64(fnv1a(seed.wrapping_add(usize_to_u64(slot)), bytes));
        let bit = usize::try_from(digest % 256).unwrap_or(0);
        state.insert(axis, bit);
    }
}

fn semantic_marks(state: &mut SpikeState7D, piece: &str) {
    if matches!(
        piece,
        "fn" | "let"
            | "var"
            | "const"
            | "mut"
            | "struct"
            | "enum"
            | "trait"
            | "impl"
            | "when"
            | "otherwise"
            | "then"
            | "return"
            | "if"
            | "else"
            | "while"
            | "for"
            | "match"
            | "state"
            | "on"
            | "entry"
            | "fire"
            | "pipeline"
            | "import"
            | "export"
    ) {
        state.insert(0, 1);
    }
    if matches!(
        piece,
        "pure" | "needs" | "requires" | "ensures" | "decreases"
    ) {
        state.insert(2, 2);
    }
    if piece.starts_with('E')
        && piece.len() == 5
        && let Ok(code) = piece[1..].parse::<usize>()
    {
        state.insert(2, code % 256);
    }
    if piece.contains("BitPlane")
        || piece.contains("Aligned")
        || piece.contains("x32")
        || piece.contains("x16")
        || piece.contains("x8")
        || piece.contains("gpu")
        || piece.contains("ptx")
        || piece.contains("spirv")
    {
        state.insert(4, 3);
    }
    if matches!(
        piece,
        "u8" | "u16"
            | "u32"
            | "u64"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "f32"
            | "f64"
            | "bool"
            | "string"
            | "any"
            | "void"
            | "Bytes"
            | "view"
    ) {
        state.insert(1, 4);
    }
    if piece.contains("test")
        || piece.contains("assert")
        || piece.contains("invariant")
        || piece.contains("total")
    {
        state.insert(5, 5);
    }
    if piece.contains('_')
        || piece
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic())
    {
        state.insert(3, 6);
    }
    if matches!(
        piece,
        "fn" | "pure" | "needs" | "when" | "otherwise" | "BitPlane<256>"
    ) {
        state.insert(6, 7);
    }
    if piece.starts_with('u') || piece.starts_with('i') || piece.starts_with('f') {
        state.insert(1, 8);
    }
}

pub fn token_state(token_id: usize, piece: &str) -> SpikeState7D {
    let mut state = SpikeState7D::empty();
    for axis in 0..AXES {
        let seed = 0x9e37_79b9_7f4a_7c15_u64
            .wrapping_mul(usize_to_u64(axis + 1))
            .wrapping_add(usize_to_u64(token_id));
        insert_hash_bits(&mut state, axis, seed, piece.as_bytes());
    }
    semantic_marks(&mut state, piece);
    state
}

pub fn role_state(role: u64) -> SpikeState7D {
    let mut state = SpikeState7D::empty();
    let bytes = role.to_le_bytes();
    for axis in 0..AXES {
        let seed = 0x517c_c1b7_2722_0a95_u64 ^ role;
        insert_hash_bits(&mut state, axis, seed, &bytes);
        state.insert(axis, usize::try_from(role % 251).unwrap_or(0));
    }
    state
}
