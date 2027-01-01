use crate::sparse_tile::{SparseTernaryMatrix, TILE_WEIGHTS};
use crate::transplant::TransplantedMatrix;
use crate::vocab_tokens::TokenCodec;
use crate::{Result, usize_to_u32};
use bpc_vault::QueryOptions;
use std::path::Path;
use std::thread;

pub const MAX_PROMPT_TOKENS: usize = 128;
pub const MAX_CONTEXT_TOKENS: usize = 32;
pub const MAX_CONTEXT_BYTES: usize = 256;
pub const TOP_KEEP: usize = 8;
pub const REPEAT_PENALTY: f32 = 0.5;
pub const BLEND: f32 = 0.18;
pub const LAYER_BLEND: f32 = 0.25;
pub const CONTEXT_WEIGHT: f32 = 0.15;
pub const IM_START: &str = "<|im_start|>";
pub const IM_END: &str = "<|im_end|>";
pub const SYSTEM_PROMPT: &str = "Ты локальный ИИ-разработчик языка B+ и Rust.";

pub fn chatml_prompt_with_system(system: &str, query: &str) -> String {
    format!(
        "{IM_START}system\n{system}{IM_END}\n{IM_START}user\n{query}{IM_END}\n{IM_START}assistant\n"
    )
}

pub fn chatml_prompt(query: &str) -> String {
    chatml_prompt_with_system(SYSTEM_PROMPT, query)
}

pub fn blend_scores(
    primary: &[(f32, u32)],
    residual: &[(f32, u32)],
    weight: f32,
) -> Vec<(f32, u32)> {
    primary
        .iter()
        .zip(residual.iter())
        .map(|((main, id), (layer, _))| {
            let mixed = ((1.0 - weight) * *main).mul_add(1.0, weight * *layer);
            (mixed, *id)
        })
        .collect()
}

pub fn build_lookup(vocab: &[String], codec: &TokenCodec) -> Vec<Vec<(Vec<u8>, u32)>> {
    let mut lookup: Vec<Vec<(Vec<u8>, u32)>> = vec![Vec::new(); 256];
    for (id, token) in vocab.iter().enumerate() {
        let Some(bytes) = codec.raw_bytes(token) else {
            continue;
        };
        if let Some(first) = bytes.first()
            && let Some(bucket) = lookup.get_mut(usize::from(*first))
        {
            bucket.push((bytes, usize_to_u32(id)));
        }
    }
    for bucket in &mut lookup {
        bucket.sort_by(|left, right| {
            right
                .0
                .len()
                .cmp(&left.0.len())
                .then_with(|| left.1.cmp(&right.1))
        });
    }
    lookup
}

pub fn tokenize(bytes: &[u8], lookup: &[Vec<(Vec<u8>, u32)>], limit: usize) -> Vec<u32> {
    let mut out = Vec::new();
    let mut position = 0_usize;
    while position < bytes.len() && out.len() < limit {
        let Some(bucket) = lookup.get(usize::from(bytes[position])) else {
            break;
        };
        let mut matched: Option<(u32, usize)> = None;
        for (piece, id) in bucket {
            let end = position.saturating_add(piece.len());
            if end <= bytes.len()
                && bytes
                    .get(position..end)
                    .is_some_and(|slice| slice == piece.as_slice())
            {
                matched = Some((*id, piece.len()));
                break;
            }
        }
        if let Some((id, length)) = matched {
            out.push(id);
            position = position.saturating_add(length);
        } else {
            position = position.saturating_add(1);
        }
    }
    out
}

pub fn vault_context(root: &Path, query: &str) -> (usize, String) {
    let vault = bpc_vault::load_index_shared(root)
        .unwrap_or_else(|_| std::sync::Arc::new(bpc_vault::build_vault(root)));
    let slice = bpc_vault::query(
        &vault,
        query,
        QueryOptions {
            layers: 127,
            budget: 1200,
        },
    );
    let count = slice
        .selected
        .len()
        .max(usize::from(!slice.text.trim().is_empty()));
    (count, slice.text)
}

pub fn add_embedding(
    matrix: &TransplantedMatrix,
    ids: &[u32],
    weight: f32,
    hidden: &mut [f32],
) -> Result<f32> {
    let cols = matrix.cols;
    if hidden.len() != cols {
        return Err(crate::NeuroError::Model(
            "embedding width mismatch".to_owned(),
        ));
    }
    let mut total = 0.0_f32;
    for id in ids {
        let row = usize::try_from(*id)
            .map_err(|_| crate::NeuroError::Format("token id overflow".to_owned()))?;
        if row >= matrix.rows {
            continue;
        }
        let start = row.saturating_mul(cols);
        for col in 0..cols {
            let trit = matrix.matrix.get(start.saturating_add(col));
            if trit != 0
                && let Some(slot) = hidden.get_mut(col)
            {
                *slot = weight.mul_add(f32::from(trit), *slot);
            }
        }
        total += weight;
    }
    Ok(total)
}

fn dot_row(matrix: &SparseTernaryMatrix, row: usize, input: &[f32]) -> f32 {
    let cols = matrix.cols;
    if row >= matrix.rows || input.len() != cols {
        return 0.0;
    }
    let start = row.saturating_mul(cols);
    let end = start.saturating_add(cols);
    let first_tile = start / TILE_WEIGHTS;
    let last_tile = end.saturating_sub(1) / TILE_WEIGHTS;
    let mut acc = 0.0_f32;
    for tile in first_tile..=last_tile {
        let Ok(position) = matrix
            .active
            .binary_search_by_key(&tile, |entry| entry.tile)
        else {
            continue;
        };
        let Some(entry) = matrix.active.get(position) else {
            continue;
        };
        let tile_start = tile.saturating_mul(TILE_WEIGHTS);
        let low = start.max(tile_start);
        let high = end.min(tile_start.saturating_add(entry.packed.len));
        for index in low..high {
            let trit = entry.packed.get(index - tile_start);
            if trit != 0
                && let Some(value) = input.get(index - start)
            {
                acc = f32::from(trit).mul_add(*value, acc);
            }
        }
    }
    acc
}

fn score_range(
    matrix: &SparseTernaryMatrix,
    input: &[f32],
    used: &[u32],
    start: usize,
    end: usize,
) -> Vec<(f32, u32)> {
    let mut scored = Vec::with_capacity(end.saturating_sub(start));
    for row in start..end {
        let id = usize_to_u32(row);
        let mut score = dot_row(matrix, row, input);
        let repeats = used.iter().filter(|value| **value == id).count();
        let penalty = f32::from(u16::try_from(repeats).unwrap_or(u16::MAX));
        score = (-REPEAT_PENALTY).mul_add(penalty, score);
        scored.push((score, id));
    }
    scored
}

pub fn score_rows(
    matrix: &SparseTernaryMatrix,
    input: &[f32],
    rows: usize,
    used: &[u32],
    lanes: usize,
) -> Vec<(f32, u32)> {
    let workers = lanes.max(1).min(rows.max(1));
    if workers <= 1 || rows < 64 {
        return score_range(matrix, input, used, 0, rows);
    }
    let chunk = rows.div_ceil(workers).max(1);
    thread::scope(|scope| {
        let mut handles = Vec::new();
        let mut start = 0_usize;
        while start < rows {
            let end = start.saturating_add(chunk).min(rows);
            handles.push(scope.spawn(move || score_range(matrix, input, used, start, end)));
            start = end;
        }
        let mut scored = Vec::with_capacity(rows);
        for handle in handles {
            scored.extend(handle.join().unwrap_or_default());
        }
        scored
    })
}

pub fn token_text(vocab: &[String], id: u32, codec: &TokenCodec) -> String {
    let Some(token) = vocab.get(id as usize) else {
        return String::new();
    };
    codec.raw_bytes(token).map_or_else(
        || token.clone(),
        |bytes| String::from_utf8_lossy(&bytes).into_owned(),
    )
}

pub fn top_entries(
    vocab: &[String],
    mut scored: Vec<(f32, u32)>,
    codec: &TokenCodec,
) -> Vec<(f32, u32, String)> {
    scored.sort_by(|left, right| {
        right
            .0
            .total_cmp(&left.0)
            .then_with(|| left.1.cmp(&right.1))
    });
    scored
        .into_iter()
        .filter(|(_, id)| usize::try_from(*id).is_ok_and(|index| index < vocab.len()))
        .take(TOP_KEEP)
        .map(|(score, id)| {
            let text = token_text(vocab, id, codec);
            (score, id, text)
        })
        .collect()
}
