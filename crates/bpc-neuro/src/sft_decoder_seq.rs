use crate::sft_decoder::{INPUT_DIM, SftDecoder};
use crate::sft_decoder_math::{add_into, dot, linear_rows, rmsnorm_rows, softmax_in_place};

pub struct LayerCache {
    pub x: Vec<f32>,
    pub a: Vec<f32>,
    pub inv_a: Vec<f32>,
    pub q: Vec<f32>,
    pub k: Vec<f32>,
    pub v: Vec<f32>,
    pub probs: Vec<f32>,
    pub attn: Vec<f32>,
    pub x1: Vec<f32>,
    pub b: Vec<f32>,
    pub inv_b: Vec<f32>,
    pub hpre: Vec<f32>,
    pub hidden: Vec<f32>,
    pub out: Vec<f32>,
}

pub struct SeqCache {
    pub t: usize,
    pub head_dim: usize,
    pub x_final_in: Vec<f32>,
    pub final_out: Vec<f32>,
    pub inv_final: Vec<f32>,
    pub probs: Vec<f32>,
    pub layers: Vec<LayerCache>,
}

fn embed_rows(
    decoder: &SftDecoder,
    base: &[f32],
    tokens: &[usize],
    rows: usize,
    dim: usize,
) -> Vec<f32> {
    let mut embedded = vec![0.0_f32; rows * dim];
    for slot in 0..base.len().min(INPUT_DIM) {
        let value = base[slot];
        if value == 0.0 {
            continue;
        }
        let row = &decoder.input_proj[slot * dim..(slot + 1) * dim];
        for (target, weight) in embedded[..dim].iter_mut().zip(row.iter()) {
            let product = value * *weight;
            *target += product;
        }
    }
    for position in 1..rows {
        let local = tokens[position - 1];
        let start = local * dim;
        if let Some(row) = decoder.token_embed.get(start..start + dim) {
            embedded[position * dim..(position + 1) * dim].copy_from_slice(row);
        }
    }
    for position in 0..rows {
        if let Some(position_row) = decoder
            .pos_embed
            .get(position * dim..(position + 1) * dim)
        {
            add_into(
                &mut embedded[position * dim..(position + 1) * dim],
                position_row,
            );
        }
    }
    embedded
}

fn attention_forward(
    query: &[f32],
    key: &[f32],
    value: &[f32],
    shape: (usize, usize, usize),
) -> (Vec<f32>, Vec<f32>) {
    let (rows, dim, heads) = shape;
    let head_dim = (dim / heads.max(1)).max(1);
    let norm = 1.0
        / f32::from(u16::try_from(head_dim.min(usize::from(u16::MAX))).unwrap_or(1)).sqrt();
    let mut probs = vec![0.0_f32; heads * rows * rows];
    let mut attn = vec![0.0_f32; rows * dim];
    for head in 0..heads {
        let base = head * head_dim;
        for row in 0..rows {
            let mut scores = vec![0.0_f32; row + 1];
            let query_row = &query[row * dim + base..row * dim + base + head_dim];
            for (source, score) in scores.iter_mut().enumerate() {
                let key_row = &key[source * dim + base..source * dim + base + head_dim];
                *score = dot(query_row, key_row) * norm;
            }
            softmax_in_place(&mut scores);
            for (source, weight) in scores.iter().enumerate() {
                probs[(head * rows + row) * rows + source] = *weight;
                let value_row = &value[source * dim + base..source * dim + base + head_dim];
                let target = &mut attn[row * dim + base..row * dim + base + head_dim];
                for (slot, item) in target.iter_mut().zip(value_row.iter()) {
                    let product = *weight * *item;
                    *slot += product;
                }
            }
        }
    }
    (probs, attn)
}

fn layer_forward(
    decoder: &SftDecoder,
    index: usize,
    hidden: Vec<f32>,
    shape: (usize, usize, usize),
) -> (Vec<f32>, LayerCache) {
    let (rows, dim, heads) = shape;
    let layer = &decoder.layers[index];
    let (normed, inv_normed) = rmsnorm_rows(&hidden, rows, dim, &layer.attn_norm);
    let query = linear_rows(&normed, rows, dim, &layer.wq, dim);
    let key = linear_rows(&normed, rows, dim, &layer.wk, dim);
    let value = linear_rows(&normed, rows, dim, &layer.wv, dim);
    let (probs, attn) = attention_forward(&query, &key, &value, (rows, dim, heads));
    let projected = linear_rows(&attn, rows, dim, &layer.wo, dim);
    let mut residual = hidden.clone();
    add_into(&mut residual, &projected);
    let (normed_mlp, inv_normed_mlp) = rmsnorm_rows(&residual, rows, dim, &layer.mlp_norm);
    let pre = linear_rows(&normed_mlp, rows, dim, &layer.w1, decoder.ff_dim);
    let activated: Vec<f32> = pre
        .iter()
        .map(|item| if *item > 0.0 { *item } else { 0.0 })
        .collect();
    let output = linear_rows(&activated, rows, decoder.ff_dim, &layer.w2, dim);
    let mut next = residual.clone();
    add_into(&mut next, &output);
    let cache = LayerCache {
        x: hidden,
        a: normed,
        inv_a: inv_normed,
        q: query,
        k: key,
        v: value,
        probs,
        attn,
        x1: residual,
        b: normed_mlp,
        inv_b: inv_normed_mlp,
        hpre: pre,
        hidden: activated,
        out: output,
    };
    (next, cache)
}

pub fn forward(decoder: &SftDecoder, base: &[f32], tokens: &[usize]) -> SeqCache {
    let rows = tokens.len();
    let dim = decoder.d_model;
    let heads = decoder.n_heads.max(1);
    let head_dim = (dim / heads).max(1);
    let mut hidden = embed_rows(decoder, base, tokens, rows, dim);
    let mut layers = Vec::with_capacity(decoder.n_layers);
    for index in 0..decoder.n_layers.min(decoder.layers.len()) {
        let (next, cache) = layer_forward(decoder, index, hidden, (rows, dim, heads));
        hidden = next;
        layers.push(cache);
    }
    let x_final_in = hidden.clone();
    let (final_out, inv_final) = rmsnorm_rows(&hidden, rows, dim, &decoder.final_norm);
    let vocab = decoder.vocab_len();
    let mut logits = linear_rows(&final_out, rows, dim, &decoder.output_proj, vocab);
    for row in logits.chunks_mut(vocab.max(1)) {
        softmax_in_place(row);
    }
    SeqCache {
        t: rows,
        head_dim,
        x_final_in,
        final_out,
        inv_final,
        probs: logits,
        layers,
    }
}
