use crate::sft_decoder::{INPUT_DIM, SftDecoder};
use crate::sft_decoder_math::{add_into, dot, linear_backward, rmsnorm_backward};
use crate::sft_decoder_opt::Grads;
use crate::sft_decoder_seq::{LayerCache, SeqCache};

fn attention_backward(
    cache: &LayerCache,
    dattn: &[f32],
    shape: (usize, usize, usize, usize),
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let (rows, dim, heads, head_dim) = shape;
    let norm = 1.0
        / f32::from(u16::try_from(head_dim.min(usize::from(u16::MAX))).unwrap_or(1)).sqrt();
    let mut grad_query = vec![0.0_f32; rows * dim];
    let mut grad_key = vec![0.0_f32; rows * dim];
    let mut grad_value = vec![0.0_f32; rows * dim];
    for head in 0..heads {
        let base = head * head_dim;
        for row in 0..rows {
            let dattn_row = &dattn[row * dim + base..row * dim + base + head_dim];
            let mut dprob = vec![0.0_f32; row + 1];
            for (source, slot) in dprob.iter_mut().enumerate() {
                let prob = cache.probs[(head * rows + row) * rows + source];
                let value_row = &cache.v[source * dim + base..source * dim + base + head_dim];
                let target = &mut grad_value[source * dim + base..source * dim + base + head_dim];
                for (slot_value, item) in target.iter_mut().zip(dattn_row.iter()) {
                    let product = prob * *item;
                    *slot_value += product;
                }
                *slot = dot(dattn_row, value_row);
            }
            let mut weighted = 0.0_f32;
            for (source, value) in dprob.iter().enumerate() {
                let product = cache.probs[(head * rows + row) * rows + source] * *value;
                weighted += product;
            }
            let query_row = &cache.q[row * dim + base..row * dim + base + head_dim];
            for (source, value) in dprob.iter().enumerate() {
                let prob = cache.probs[(head * rows + row) * rows + source];
                let dscore = prob * (*value - weighted) * norm;
                let key_row = &cache.k[source * dim + base..source * dim + base + head_dim];
                let grad_query_row =
                    &mut grad_query[row * dim + base..row * dim + base + head_dim];
                let grad_key_row =
                    &mut grad_key[source * dim + base..source * dim + base + head_dim];
                for slot in 0..head_dim {
                    let query_part = dscore * key_row[slot];
                    let key_part = dscore * query_row[slot];
                    grad_query_row[slot] += query_part;
                    grad_key_row[slot] += key_part;
                }
            }
        }
    }
    (grad_query, grad_key, grad_value)
}

fn layer_backward(
    decoder: &SftDecoder,
    index: usize,
    cache: &LayerCache,
    hidden_grad: &[f32],
    grads: &mut Grads,
) -> Vec<f32> {
    let rows = cache.inv_a.len();
    let dim = decoder.d_model;
    let ff_dim = decoder.ff_dim;
    let heads = decoder.n_heads.max(1);
    let model_layer = &decoder.layers[index];
    let grad_layer = &mut grads.layers[index];
    let mut dhidden = vec![0.0_f32; rows * ff_dim];
    linear_backward(
        hidden_grad,
        (rows, ff_dim, dim),
        &cache.hidden,
        &model_layer.w2,
        &mut grad_layer.w2,
        &mut dhidden,
    );
    let mut dpre = vec![0.0_f32; rows * ff_dim];
    for (slot, value) in dpre.iter_mut().enumerate() {
        if cache.hpre.get(slot).copied().unwrap_or(0.0) > 0.0 {
            *value = dhidden.get(slot).copied().unwrap_or(0.0);
        }
    }
    let mut dnormed = vec![0.0_f32; rows * dim];
    linear_backward(
        &dpre,
        (rows, dim, ff_dim),
        &cache.b,
        &model_layer.w1,
        &mut grad_layer.w1,
        &mut dnormed,
    );
    let mut residual_grad = hidden_grad.to_vec();
    rmsnorm_backward(
        &dnormed,
        (rows, dim),
        &cache.x1,
        &cache.inv_b,
        &model_layer.mlp_norm,
        &mut grad_layer.mlp_norm,
        &mut residual_grad,
    );
    let mut dattn = vec![0.0_f32; rows * dim];
    linear_backward(
        &residual_grad,
        (rows, dim, dim),
        &cache.attn,
        &model_layer.wo,
        &mut grad_layer.wo,
        &mut dattn,
    );
    let head_dim = (dim / heads).max(1);
    let (grad_query, grad_key, grad_value) =
        attention_backward(cache, &dattn, (rows, dim, heads, head_dim));
    let mut dnormed_input = vec![0.0_f32; rows * dim];
    let mut branch = vec![0.0_f32; rows * dim];
    linear_backward(
        &grad_query,
        (rows, dim, dim),
        &cache.a,
        &model_layer.wq,
        &mut grad_layer.wq,
        &mut branch,
    );
    add_into(&mut dnormed_input, &branch);
    linear_backward(
        &grad_key,
        (rows, dim, dim),
        &cache.a,
        &model_layer.wk,
        &mut grad_layer.wk,
        &mut branch,
    );
    add_into(&mut dnormed_input, &branch);
    linear_backward(
        &grad_value,
        (rows, dim, dim),
        &cache.a,
        &model_layer.wv,
        &mut grad_layer.wv,
        &mut branch,
    );
    add_into(&mut dnormed_input, &branch);
    let mut output_grad = residual_grad;
    rmsnorm_backward(
        &dnormed_input,
        (rows, dim),
        &cache.x,
        &cache.inv_a,
        &model_layer.attn_norm,
        &mut grad_layer.attn_norm,
        &mut output_grad,
    );
    output_grad
}

pub fn backward(
    decoder: &SftDecoder,
    cache: &SeqCache,
    tokens: &[usize],
    base: &[f32],
    dlogits: &[f32],
    grads: &mut Grads,
) {
    let rows = cache.t;
    let dim = decoder.d_model;
    let vocab = decoder.vocab_len();
    let mut dfinal = vec![0.0_f32; rows * dim];
    linear_backward(
        dlogits,
        (rows, dim, vocab),
        &cache.final_out,
        &decoder.output_proj,
        &mut grads.output_proj,
        &mut dfinal,
    );
    let mut hidden_grad = vec![0.0_f32; rows * dim];
    rmsnorm_backward(
        &dfinal,
        (rows, dim),
        &cache.x_final_in,
        &cache.inv_final,
        &decoder.final_norm,
        &mut grads.final_norm,
        &mut hidden_grad,
    );
    for index in (0..decoder.layers.len()).rev() {
        let Some(layer_cache) = cache.layers.get(index) else {
            continue;
        };
        hidden_grad = layer_backward(decoder, index, layer_cache, &hidden_grad, grads);
    }
    for slot in 0..base.len().min(INPUT_DIM) {
        let value = base[slot];
        if value == 0.0 {
            continue;
        }
        let row = &mut grads.input_proj[slot * dim..(slot + 1) * dim];
        for (cell, grad) in row.iter_mut().zip(hidden_grad[..dim].iter()) {
            let product = value * *grad;
            *cell += product;
        }
    }
    for position in 1..rows {
        let local = tokens[position - 1];
        let start = local * dim;
        if let Some(row) = grads.token_embed.get_mut(start..start + dim) {
            add_into(row, &hidden_grad[position * dim..(position + 1) * dim]);
        }
    }
    for position in 0..rows {
        let start = position * dim;
        if let Some(row) = grads.pos_embed.get_mut(start..start + dim) {
            add_into(row, &hidden_grad[position * dim..(position + 1) * dim]);
        }
    }
}
