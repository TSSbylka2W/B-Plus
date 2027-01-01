use crate::sft_decoder::{LayerWeights, SftDecoder};
use rayon::prelude::*;

pub const LABEL_SMOOTHING: f32 = 0.2;
const WEIGHT_DECAY: f32 = 1.0e-4;
const BETA1: f32 = 0.9;
const BETA2: f32 = 0.999;
const ADAM_EPS: f32 = 1.0e-8;

pub struct Grads {
    pub token_embed: Vec<f32>,
    pub pos_embed: Vec<f32>,
    pub input_proj: Vec<f32>,
    pub layers: Vec<LayerWeights>,
    pub final_norm: Vec<f32>,
    pub output_proj: Vec<f32>,
}

fn zeros(len: usize) -> Vec<f32> {
    vec![0.0_f32; len]
}

fn zero_layer(d_model: usize, ff_dim: usize) -> LayerWeights {
    LayerWeights {
        attn_norm: zeros(d_model),
        mlp_norm: zeros(d_model),
        wq: zeros(d_model * d_model),
        wk: zeros(d_model * d_model),
        wv: zeros(d_model * d_model),
        wo: zeros(d_model * d_model),
        w1: zeros(d_model * ff_dim),
        w2: zeros(ff_dim * d_model),
    }
}

impl Grads {
    pub fn zeros(decoder: &SftDecoder) -> Self {
        let d = decoder.d_model;
        let ff = decoder.ff_dim;
        Self {
            token_embed: zeros(decoder.token_embed.len()),
            pos_embed: zeros(decoder.pos_embed.len()),
            input_proj: zeros(decoder.input_proj.len()),
            layers: (0..decoder.layers.len())
                .map(|_| zero_layer(d, ff))
                .collect(),
            final_norm: zeros(d),
            output_proj: zeros(decoder.output_proj.len()),
        }
    }

    pub fn clear(&mut self) {
        self.token_embed.fill(0.0);
        self.pos_embed.fill(0.0);
        self.input_proj.fill(0.0);
        for layer in &mut self.layers {
            layer.attn_norm.fill(0.0);
            layer.mlp_norm.fill(0.0);
            layer.wq.fill(0.0);
            layer.wk.fill(0.0);
            layer.wv.fill(0.0);
            layer.wo.fill(0.0);
            layer.w1.fill(0.0);
            layer.w2.fill(0.0);
        }
        self.final_norm.fill(0.0);
        self.output_proj.fill(0.0);
    }
}

fn adam_tensor(
    param: &mut [f32],
    m: &mut [f32],
    v: &mut [f32],
    grad: &[f32],
    lr: f32,
    bc: (f32, f32),
) {
    let (bc1, bc2) = bc;
    param
        .par_iter_mut()
        .zip(m.par_iter_mut())
        .zip(v.par_iter_mut())
        .zip(grad.par_iter())
        .for_each(|(((weight, m_slot), v_slot), g)| {
            let decay = WEIGHT_DECAY * *weight;
            let total = *g + decay;
            let old_first = BETA1 * *m_slot;
            let new_first = (1.0 - BETA1) * total;
            let first = old_first + new_first;
            let old_second = BETA2 * *v_slot;
            let squared = total * total;
            let new_second = (1.0 - BETA2) * squared;
            let second = old_second + new_second;
            *m_slot = first;
            *v_slot = second;
            let m_hat = first * bc1;
            let v_hat = second * bc2;
            let denom = v_hat.sqrt() + ADAM_EPS;
            let update = lr * m_hat / denom;
            *weight -= update;
        });
}

fn adam_layer(
    layer: &mut LayerWeights,
    grad: &LayerWeights,
    m: &mut LayerWeights,
    v: &mut LayerWeights,
    step: (f32, f32, f32),
) {
    let (lr, bc1, bc2) = step;
    adam_tensor(
        &mut layer.attn_norm,
        &mut m.attn_norm,
        &mut v.attn_norm,
        &grad.attn_norm,
        lr,
        (bc1, bc2),
    );
    adam_tensor(
        &mut layer.mlp_norm,
        &mut m.mlp_norm,
        &mut v.mlp_norm,
        &grad.mlp_norm,
        lr,
        (bc1, bc2),
    );
    adam_tensor(
        &mut layer.wq,
        &mut m.wq,
        &mut v.wq,
        &grad.wq,
        lr,
        (bc1, bc2),
    );
    adam_tensor(
        &mut layer.wk,
        &mut m.wk,
        &mut v.wk,
        &grad.wk,
        lr,
        (bc1, bc2),
    );
    adam_tensor(
        &mut layer.wv,
        &mut m.wv,
        &mut v.wv,
        &grad.wv,
        lr,
        (bc1, bc2),
    );
    adam_tensor(
        &mut layer.wo,
        &mut m.wo,
        &mut v.wo,
        &grad.wo,
        lr,
        (bc1, bc2),
    );
    adam_tensor(
        &mut layer.w1,
        &mut m.w1,
        &mut v.w1,
        &grad.w1,
        lr,
        (bc1, bc2),
    );
    adam_tensor(
        &mut layer.w2,
        &mut m.w2,
        &mut v.w2,
        &grad.w2,
        lr,
        (bc1, bc2),
    );
}

pub struct Optimizer {
    m: Grads,
    v: Grads,
    lr: f32,
    step: u32,
}

impl Optimizer {
    pub fn new(decoder: &SftDecoder) -> Self {
        Self {
            m: Grads::zeros(decoder),
            v: Grads::zeros(decoder),
            lr: 1.0e-3,
            step: 0,
        }
    }

    pub fn update(&mut self, decoder: &mut SftDecoder, grads: &Grads) {
        self.step = self.step.saturating_add(1);
        let t = self.step.min(60);
        let exponent = i32::try_from(t).unwrap_or(60);
        let bc1 = 1.0 / (1.0 - BETA1.powi(exponent));
        let bc2 = 1.0 / (1.0 - BETA2.powi(exponent));
        let lr = self.lr;
        adam_tensor(
            &mut decoder.token_embed,
            &mut self.m.token_embed,
            &mut self.v.token_embed,
            &grads.token_embed,
            lr,
            (bc1, bc2),
        );
        adam_tensor(
            &mut decoder.pos_embed,
            &mut self.m.pos_embed,
            &mut self.v.pos_embed,
            &grads.pos_embed,
            lr,
            (bc1, bc2),
        );
        adam_tensor(
            &mut decoder.input_proj,
            &mut self.m.input_proj,
            &mut self.v.input_proj,
            &grads.input_proj,
            lr,
            (bc1, bc2),
        );
        adam_tensor(
            &mut decoder.final_norm,
            &mut self.m.final_norm,
            &mut self.v.final_norm,
            &grads.final_norm,
            lr,
            (bc1, bc2),
        );
        adam_tensor(
            &mut decoder.output_proj,
            &mut self.m.output_proj,
            &mut self.v.output_proj,
            &grads.output_proj,
            lr,
            (bc1, bc2),
        );
        for index in 0..decoder.layers.len() {
            if let (Some(layer), Some(grad), Some(m), Some(v)) = (
                decoder.layers.get_mut(index),
                grads.layers.get(index),
                self.m.layers.get_mut(index),
                self.v.layers.get_mut(index),
            ) {
                adam_layer(layer, grad, m, v, (lr, bc1, bc2));
            }
        }
    }
}
