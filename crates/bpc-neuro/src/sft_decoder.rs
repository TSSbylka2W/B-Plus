use crate::{NeuroError, Result};

pub use crate::sft_decoder_features::features;
pub(crate) use crate::sft_decoder_features::INPUT_DIM;
pub(crate) use crate::sft_decoder_features::STEP_DIM;

pub const SFT_DECODER_NAME: &str = "sft.decoder";
pub const SFT_DECODER_KIND: u32 = 0x7D00_0004;
pub const EMBED_DIM: usize = 16;
pub const TOTAL_INPUT: usize = INPUT_DIM + EMBED_DIM + STEP_DIM;
pub const HIDDEN_DIM: usize = 96;
const SFT_MAGIC: [u8; 4] = *b"SFT1";

#[derive(Clone, Debug)]
pub struct SftDecoder {
    pub tokens: Vec<u32>,
    pub embed: Vec<f32>,
    pub w1: Vec<f32>,
    pub b1: Vec<f32>,
    pub w2: Vec<f32>,
    pub b2: Vec<f32>,
}

fn fnv(seed: u64, bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ seed;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn sigmoid_seed(seed: u64) -> f32 {
    let hash = fnv(seed, b"sft-decoder-init");
    let unit = f32::from(u16::try_from(hash & 0xffff).unwrap_or(0)) / 65535.0;
    unit.mul_add(0.2, -0.1)
}

fn init_vectors(count: usize, seed: u64) -> Vec<f32> {
    (0..count)
        .map(|index| sigmoid_seed(seed.wrapping_add(crate::usize_to_u64(index))))
        .collect()
}

impl SftDecoder {
    pub fn new(tokens: Vec<u32>) -> Self {
        let vocab = tokens.len();
        let embed = init_vectors((vocab + 1) * EMBED_DIM, 11);
        let w1 = init_vectors(TOTAL_INPUT * HIDDEN_DIM, 101);
        let b1 = vec![0.0_f32; HIDDEN_DIM];
        let w2 = init_vectors(HIDDEN_DIM * vocab, 907);
        let b2 = vec![0.0_f32; vocab];
        Self {
            tokens,
            embed,
            w1,
            b1,
            w2,
            b2,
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

    pub fn hidden(
        &self,
        input: &[f32],
        hidden: &mut [f32],
        logits: &mut [f32],
        probs: &mut [f32],
    ) {
        let vocab = self.vocab_len();
        for (index, slot) in hidden.iter_mut().enumerate() {
            let mut sum = self.b1.get(index).copied().unwrap_or(0.0);
            for (feature_index, feature) in input.iter().enumerate() {
                let weight = self
                    .w1
                    .get(feature_index * HIDDEN_DIM + index)
                    .copied()
                    .unwrap_or(0.0);
                sum = (*feature).mul_add(weight, sum);
            }
            *slot = sum.tanh();
        }
        let mut best = f32::NEG_INFINITY;
        for (index, slot) in logits.iter_mut().take(vocab).enumerate() {
            let mut sum = self.b2.get(index).copied().unwrap_or(0.0);
            for (h, value) in hidden.iter().enumerate() {
                let weight = self
                    .w2
                    .get(h * vocab + index)
                    .copied()
                    .unwrap_or(0.0);
                sum = (*value).mul_add(weight, sum);
            }
            *slot = sum;
            best = best.max(sum);
        }
        let mut total = 0.0_f32;
        for index in 0..vocab {
            let value = (logits.get(index).copied().unwrap_or(best) - best).exp();
            if let Some(slot) = probs.get_mut(index) {
                *slot = value;
            }
            total += value;
        }
        let inverse = if total > 0.0 { 1.0 / total } else { 0.0 };
        for slot in probs.iter_mut().take(vocab) {
            *slot *= inverse;
        }
    }

    pub fn prepare_input(
        &self,
        base: &[f32],
        prev: usize,
        step: usize,
        out: &mut [f32],
    ) {
        out[..INPUT_DIM].copy_from_slice(base);
        for e in 0..EMBED_DIM {
            out[INPUT_DIM + e] = self.embed.get(prev * EMBED_DIM + e).copied().unwrap_or(0.0);
        }
        let position_start = INPUT_DIM + EMBED_DIM;
        out[position_start..].fill(0.0);
        let position = step.min(STEP_DIM - 1);
        out[position_start + position] = 1.0;
    }

    pub fn generate(&self, base: &[f32], max_new: usize) -> Vec<(u32, f32)> {
        let vocab = self.vocab_len();
        if vocab == 0 || base.len() != INPUT_DIM {
            return Vec::new();
        }
        let mut input = vec![0.0_f32; TOTAL_INPUT];
        let mut hidden = vec![0.0_f32; HIDDEN_DIM];
        let mut logits = vec![0.0_f32; vocab];
        let mut probs = vec![0.0_f32; vocab];
        let mut prev = self.start_row();
        let mut out: Vec<(u32, f32)> = Vec::new();
        for step in 0..max_new.max(1) {
            self.prepare_input(base, prev, step, &mut input);
            self.hidden(&input, &mut hidden, &mut logits, &mut probs);
            let mut best_index = 0_usize;
            let mut best = f32::NEG_INFINITY;
            for (index, value) in probs.iter().enumerate() {
                let mut score = *value;
                if let Some(&token) = self.tokens.get(index) {
                    let window_start = out.len().saturating_sub(4);
                    if out[window_start..].iter().any(|recent| recent.0 == token) {
                        score *= 0.2;
                    }
                }
                if score > best {
                    best = score;
                    best_index = index;
                }
            }
            let Some(&token) = self.tokens.get(best_index) else {
                break;
            };
            out.push((token, best));
            prev = best_index;
        }
        out
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        let vocab = self.vocab_len();
        let mut out = Vec::new();
        out.extend_from_slice(&SFT_MAGIC);
        for value in [
            INPUT_DIM,
            HIDDEN_DIM,
            EMBED_DIM,
            vocab,
        ] {
            let small = u32::try_from(value)
                .map_err(|_| NeuroError::Format("sft decoder dimension overflow".to_owned()))?;
            out.extend_from_slice(&small.to_le_bytes());
        }
        for token in &self.tokens {
            out.extend_from_slice(&token.to_le_bytes());
        }
        for values in [&self.embed, &self.w1, &self.b1, &self.w2, &self.b2] {
            for value in values {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.get(..4) != Some(SFT_MAGIC.as_slice()) {
            return Err(NeuroError::Format("not an SFT1 payload".to_owned()));
        }
        let mut cursor = 4_usize;
        let mut read_u32 = || -> Result<u32> {
            let end = cursor
                .checked_add(4)
                .ok_or_else(|| NeuroError::Format("sft decoder overflow".to_owned()))?;
            let slice = bytes
                .get(cursor..end)
                .ok_or_else(|| NeuroError::Format("sft decoder truncated".to_owned()))?;
            cursor = end;
            let array: [u8; 4] = slice
                .try_into()
                .map_err(|_| NeuroError::Format("sft decoder word".to_owned()))?;
            Ok(u32::from_le_bytes(array))
        };
        let input_dim = usize::try_from(read_u32()?).unwrap_or(0);
        let hidden = usize::try_from(read_u32()?).unwrap_or(0);
        let embed_dim = usize::try_from(read_u32()?).unwrap_or(0);
        let vocab = usize::try_from(read_u32()?).unwrap_or(0);
        if input_dim != INPUT_DIM || hidden != HIDDEN_DIM || embed_dim != EMBED_DIM {
            return Err(NeuroError::Format("sft decoder shape mismatch".to_owned()));
        }
        let mut tokens = Vec::with_capacity(vocab.min(4096));
        for _ in 0..vocab {
            tokens.push(read_u32()?);
        }
        let float_count = (vocab + 1) * EMBED_DIM
            + TOTAL_INPUT * HIDDEN_DIM
            + HIDDEN_DIM
            + HIDDEN_DIM * vocab
            + vocab;
        let mut values = Vec::with_capacity(float_count.min(1_000_000));
        for _ in 0..float_count {
            let end = cursor
                .checked_add(4)
                .ok_or_else(|| NeuroError::Format("sft decoder overflow".to_owned()))?;
            let slice = bytes
                .get(cursor..end)
                .ok_or_else(|| NeuroError::Format("sft decoder truncated".to_owned()))?;
            cursor = end;
            let array: [u8; 4] = slice
                .try_into()
                .map_err(|_| NeuroError::Format("sft decoder float".to_owned()))?;
            values.push(f32::from_le_bytes(array));
        }
        if cursor != bytes.len() {
            return Err(NeuroError::Format("sft decoder trailing bytes".to_owned()));
        }
        let mut offset = 0_usize;
        let take = |count: usize, offset: &mut usize| -> Result<Vec<f32>> {
            let end = offset.saturating_add(count);
            let slice = values
                .get(*offset..end)
                .ok_or_else(|| NeuroError::Format("sft decoder section".to_owned()))?;
            *offset = end;
            Ok(slice.to_vec())
        };
        let embed = take((vocab + 1) * EMBED_DIM, &mut offset)?;
        let w1 = take(TOTAL_INPUT * HIDDEN_DIM, &mut offset)?;
        let b1 = take(HIDDEN_DIM, &mut offset)?;
        let w2 = take(HIDDEN_DIM * vocab, &mut offset)?;
        let b2 = take(vocab, &mut offset)?;
        Ok(Self {
            tokens,
            embed,
            w1,
            b1,
            w2,
            b2,
        })
    }
}
