use crate::{NeuroError, Result};

pub use crate::sft_decoder_features::features;
pub(crate) use crate::sft_decoder_features::INPUT_DIM;

pub const SFT_DECODER_NAME: &str = "sft.decoder";
pub const SFT_DECODER_KIND: u32 = 0x7D00_0004;
pub const SFT_MAGIC: [u8; 4] = *b"SFT2";
pub const DECODER_D_MODEL: usize = 512;
pub const DECODER_HEADS: usize = 8;
pub const DECODER_LAYERS: usize = 8;
pub const DECODER_FF: usize = 2048;
pub const DECODER_MAX_POS: usize = 64;
pub const HIDDEN_DIM: usize = DECODER_D_MODEL;
pub const EMBED_DIM: usize = DECODER_D_MODEL;
pub use crate::sft_sampler::{SAMPLE_TEMPERATURE, SAMPLE_TOP_K, SAMPLE_TOP_P};
use crate::sft_decoder_math::fill_uniform;
use crate::sft_sampler::{sample_index, seed_for_base};

#[derive(Clone, Debug)]
pub struct LayerWeights {
    pub attn_norm: Vec<f32>,
    pub mlp_norm: Vec<f32>,
    pub wq: Vec<f32>,
    pub wk: Vec<f32>,
    pub wv: Vec<f32>,
    pub wo: Vec<f32>,
    pub w1: Vec<f32>,
    pub w2: Vec<f32>,
}

#[derive(Clone, Debug)]
pub struct SftDecoder {
    pub tokens: Vec<u32>,
    pub d_model: usize,
    pub n_heads: usize,
    pub n_layers: usize,
    pub ff_dim: usize,
    pub max_pos: usize,
    pub token_embed: Vec<f32>,
    pub pos_embed: Vec<f32>,
    pub input_proj: Vec<f32>,
    pub layers: Vec<LayerWeights>,
    pub final_norm: Vec<f32>,
    pub output_proj: Vec<f32>,
}

fn scaled(scale_base: f32, dim: usize) -> f32 {
    scale_base / (f32::from(u16::try_from(dim.min(usize::from(u16::MAX))).unwrap_or(1))).sqrt()
}

fn init_layer(d_model: usize, ff_dim: usize, seed: u64) -> LayerWeights {
    let attn_norm = vec![1.0_f32; d_model];
    let mlp_norm = vec![1.0_f32; d_model];
    let mut wq = vec![0.0_f32; d_model * d_model];
    let mut wk = vec![0.0_f32; d_model * d_model];
    let mut wv = vec![0.0_f32; d_model * d_model];
    let mut wo = vec![0.0_f32; d_model * d_model];
    let mut w1 = vec![0.0_f32; d_model * ff_dim];
    let mut w2 = vec![0.0_f32; ff_dim * d_model];
    let attn_scale = scaled(1.0, d_model);
    fill_uniform(&mut wq, seed ^ 1, attn_scale);
    fill_uniform(&mut wk, seed ^ 2, attn_scale);
    fill_uniform(&mut wv, seed ^ 3, attn_scale);
    fill_uniform(&mut wo, seed ^ 4, attn_scale);
    fill_uniform(&mut w1, seed ^ 5, attn_scale);
    fill_uniform(&mut w2, seed ^ 6, scaled(1.0, ff_dim));
    LayerWeights {
        attn_norm,
        mlp_norm,
        wq,
        wk,
        wv,
        wo,
        w1,
        w2,
    }
}

impl SftDecoder {
    pub fn new(tokens: Vec<u32>) -> Self {
        Self::with_config(
            tokens,
            DECODER_D_MODEL,
            DECODER_HEADS,
            DECODER_LAYERS,
            DECODER_FF,
            DECODER_MAX_POS,
        )
    }

    pub fn with_config(
        tokens: Vec<u32>,
        d_model: usize,
        n_heads: usize,
        n_layers: usize,
        ff_dim: usize,
        max_pos: usize,
    ) -> Self {
        let vocab = tokens.len();
        let mut token_embed = vec![0.0_f32; vocab * d_model];
        let mut pos_embed = vec![0.0_f32; max_pos * d_model];
        let mut input_proj = vec![0.0_f32; INPUT_DIM * d_model];
        fill_uniform(&mut token_embed, 11, 0.02);
        fill_uniform(&mut pos_embed, 17, 0.01);
        fill_uniform(&mut input_proj, 23, scaled(1.0, INPUT_DIM));
        let mut layers = Vec::with_capacity(n_layers);
        for index in 0..n_layers {
            let seed = 0x51F2_7A19_u64
                .wrapping_add(crate::usize_to_u64(index).wrapping_mul(0x9E37_79B9));
            layers.push(init_layer(d_model, ff_dim, seed));
        }
        let final_norm = vec![1.0_f32; d_model];
        let mut output_proj = vec![0.0_f32; d_model * vocab.max(1)];
        fill_uniform(&mut output_proj, 907, 0.02);
        if vocab == 0 {
            output_proj.clear();
        }
        Self {
            tokens,
            d_model,
            n_heads,
            n_layers,
            ff_dim,
            max_pos,
            token_embed,
            pos_embed,
            input_proj,
            layers,
            final_norm,
            output_proj,
        }
    }

    pub fn vocab_len(&self) -> usize {
        self.tokens.len()
    }

    pub fn start_row(&self) -> usize {
        self.tokens.len()
    }

    pub fn local_of(&self, token: u32) -> Option<usize> {
        self.tokens.iter().position(|item| *item == token)
    }

    pub fn output_probs(&self, hidden: &[f32]) -> Vec<f32> {
        let vocab = self.vocab_len();
        let mut logits = vec![0.0_f32; vocab];
        if vocab == 0 || hidden.len() != self.d_model {
            return logits;
        }
        crate::sft_decoder_math::linear_rows(
            hidden,
            1,
            self.d_model,
            &self.output_proj,
            vocab,
        )
        .into_iter()
        .enumerate()
        .for_each(|(index, value)| {
            if let Some(slot) = logits.get_mut(index) {
                *slot = value;
            }
        });
        crate::sft_decoder_math::softmax_in_place(&mut logits);
        logits
    }

    pub fn generate(&self, base: &[f32], max_new: usize) -> Vec<(u32, f32)> {
        let vocab = self.vocab_len();
        if vocab == 0 || base.len() != INPUT_DIM || self.d_model == 0 {
            return Vec::new();
        }
        crate::configure_compute_threads();
        let seed = seed_for_base(base);
        let mut cache = crate::sft_decoder_infer::StepCache::new(self);
        let mut out: Vec<(u32, f32)> = Vec::new();
        let mut prev_index = self.start_row();
        for step in 0..max_new.max(1) {
            if step >= self.max_pos {
                break;
            }
            let previous = out.last().map(|(token, _)| *token);
            let hidden = crate::sft_decoder_infer::step_hidden(self, base, previous, &mut cache);
            let probs = self.output_probs(&hidden);
            let history: Vec<u32> = out.iter().map(|(token, _)| *token).collect();
            let Some((index, score)) = sample_index(&probs, &self.tokens, &history, seed, step, prev_index)
            else {
                break;
            };
            let Some(token) = self.tokens.get(index).copied() else {
                break;
            };
            out.push((token, score));
            prev_index = index;
        }
        out
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        crate::sft_decoder_io::encode(self)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        crate::sft_decoder_io::decode(bytes)
    }

    pub fn parameter_count(&self) -> usize {
        self.token_embed.len()
            + self.pos_embed.len()
            + self.input_proj.len()
            + self.layers.iter().map(layer_params).sum::<usize>()
            + self.final_norm.len()
            + self.output_proj.len()
    }
}

pub fn layer_params(layer: &LayerWeights) -> usize {
    layer.attn_norm.len()
        + layer.mlp_norm.len()
        + layer.wq.len()
        + layer.wk.len()
        + layer.wv.len()
        + layer.wo.len()
        + layer.w1.len()
        + layer.w2.len()
}

pub fn format_mismatch(detail: &str) -> NeuroError {
    NeuroError::Format(detail.to_owned())
}
