use crate::sft_decoder::SftDecoder;
use crate::sft_decoder_math::{
    add_into, dot, linear_rows, rmsnorm_rows, softmax_in_place,
};

pub struct StepCache {
    pub keys: Vec<Vec<f32>>,
    pub values: Vec<Vec<f32>>,
    pub len: usize,
}

impl StepCache {
    pub fn new(decoder: &SftDecoder) -> Self {
        let size = decoder.max_pos.saturating_mul(decoder.d_model);
        Self {
            keys: vec![vec![0.0_f32; size]; decoder.n_layers],
            values: vec![vec![0.0_f32; size]; decoder.n_layers],
            len: 0,
        }
    }
}

fn base_input(
    decoder: &SftDecoder,
    base: &[f32],
    previous: Option<u32>,
    position: usize,
) -> Vec<f32> {
    let dim = decoder.d_model;
    let mut hidden = vec![0.0_f32; dim];
    if position == 0 {
        for slot in 0..base.len().min(crate::sft_decoder::INPUT_DIM) {
            let value = base[slot];
            if value == 0.0 {
                continue;
            }
            let row = &decoder.input_proj[slot * dim..(slot + 1) * dim];
            for (target, weight) in hidden.iter_mut().zip(row.iter()) {
                let product = value * *weight;
                *target += product;
            }
        }
    } else if let Some(token) = previous
        && let Some(local) = decoder.local_of(token)
    {
        let start = local * dim;
        if let Some(row) = decoder.token_embed.get(start..start + dim) {
            hidden.copy_from_slice(row);
        }
    } else if let Some(row) = decoder.token_embed.get(0..dim) {
        hidden.copy_from_slice(row);
    }
    if let Some(position_row) = decoder.pos_embed.get(position * dim..(position + 1) * dim) {
        add_into(&mut hidden, position_row);
    }
    hidden
}

struct LayerContext<'a> {
    decoder: &'a SftDecoder,
    position: usize,
    keys: &'a [f32],
    values: &'a [f32],
}

fn attention_step(query: &[f32], context: &LayerContext<'_>) -> Vec<f32> {
    let decoder = context.decoder;
    let dim = decoder.d_model;
    let heads = decoder.n_heads.max(1);
    let head_dim = (dim / heads).max(1);
    let mut output = vec![0.0_f32; dim];
    let positions = context.position + 1;
    let norm = 1.0
        / f32::from(u16::try_from(head_dim.min(usize::from(u16::MAX))).unwrap_or(1)).sqrt();
    for head in 0..heads {
        let start = head * head_dim;
        let end = (start + head_dim).min(dim);
        let width = end - start;
        let mut scores = vec![0.0_f32; positions];
        for (slot, score) in scores.iter_mut().enumerate() {
            let key_start = slot * dim + start;
            *score = dot(
                &query[start..end],
                &context.keys[key_start..key_start + width],
            ) * norm;
        }
        softmax_in_place(&mut scores);
        for (slot, weight) in scores.iter().enumerate() {
            if *weight == 0.0 {
                continue;
            }
            let value_start = slot * dim + start;
            let value_row = &context.values[value_start..value_start + width];
            for (target, value) in output[start..end].iter_mut().zip(value_row.iter()) {
                let product = *weight * *value;
                *target += product;
            }
        }
    }
    output
}

fn layer_step(
    decoder: &SftDecoder,
    index: usize,
    hidden: &[f32],
    position: usize,
    cache: &mut StepCache,
) -> Vec<f32> {
    let dim = decoder.d_model;
    let layer = &decoder.layers[index];
    let (normed, _) = rmsnorm_rows(hidden, 1, dim, &layer.attn_norm);
    let query = linear_rows(&normed, 1, dim, &layer.wq, dim);
    let key = linear_rows(&normed, 1, dim, &layer.wk, dim);
    let value = linear_rows(&normed, 1, dim, &layer.wv, dim);
    if let Some(keys) = cache.keys.get_mut(index) {
        let start = position * dim;
        if start + dim <= keys.len() {
            keys[start..start + dim].copy_from_slice(&key);
        }
    }
    if let Some(values) = cache.values.get_mut(index) {
        let start = position * dim;
        if start + dim <= values.len() {
            values[start..start + dim].copy_from_slice(&value);
        }
    }
    let context = LayerContext {
        decoder,
        position,
        keys: cache.keys[index].as_slice(),
        values: cache.values[index].as_slice(),
    };
    let attention = attention_step(&query, &context);
    let projected = linear_rows(&attention, 1, dim, &layer.wo, dim);
    let mut residual = hidden.to_vec();
    add_into(&mut residual, &projected);
    let (normed_mlp, _) = rmsnorm_rows(&residual, 1, dim, &layer.mlp_norm);
    let pre = linear_rows(&normed_mlp, 1, dim, &layer.w1, decoder.ff_dim);
    let activated: Vec<f32> = pre
        .into_iter()
        .map(|item| if item > 0.0 { item } else { 0.0 })
        .collect();
    let down = linear_rows(&activated, 1, decoder.ff_dim, &layer.w2, dim);
    add_into(&mut residual, &down);
    residual
}

pub fn step_hidden(
    decoder: &SftDecoder,
    base: &[f32],
    previous: Option<u32>,
    cache: &mut StepCache,
) -> Vec<f32> {
    let dim = decoder.d_model;
    let position = cache.len;
    let mut hidden = base_input(decoder, base, previous, position);
    if dim == 0 {
        return hidden;
    }
    for index in 0..decoder.n_layers.min(decoder.layers.len()) {
        hidden = layer_step(decoder, index, &hidden, position, cache);
    }
    cache.len = position.saturating_add(1);
    rmsnorm_rows(&hidden, 1, dim, &decoder.final_norm).0
}
