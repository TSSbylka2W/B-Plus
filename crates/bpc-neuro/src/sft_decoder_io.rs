use crate::sft_decoder::{
    INPUT_DIM, LayerWeights, SFT_MAGIC, SftDecoder, format_mismatch,
};
use crate::Result;

fn push_u32(out: &mut Vec<u8>, value: usize) -> Result<()> {
    let small = u32::try_from(value)
        .map_err(|_| format_mismatch("sft decoder dimension overflow"))?;
    out.extend_from_slice(&small.to_le_bytes());
    Ok(())
}

fn push_floats(out: &mut Vec<u8>, values: &[f32]) {
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
}

fn push_layer(out: &mut Vec<u8>, layer: &LayerWeights) {
    for values in [
        layer.attn_norm.as_slice(),
        layer.mlp_norm.as_slice(),
        layer.wq.as_slice(),
        layer.wk.as_slice(),
        layer.wv.as_slice(),
        layer.wo.as_slice(),
        layer.w1.as_slice(),
        layer.w2.as_slice(),
    ] {
        push_floats(out, values);
    }
}

pub fn encode(decoder: &SftDecoder) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(&SFT_MAGIC);
    for value in [
        decoder.d_model,
        decoder.n_heads,
        decoder.n_layers,
        decoder.ff_dim,
        decoder.max_pos,
        INPUT_DIM,
        decoder.tokens.len(),
    ] {
        push_u32(&mut out, value)?;
    }
    for token in &decoder.tokens {
        out.extend_from_slice(&token.to_le_bytes());
    }
    push_floats(&mut out, &decoder.token_embed);
    push_floats(&mut out, &decoder.pos_embed);
    push_floats(&mut out, &decoder.input_proj);
    for layer in &decoder.layers {
        push_layer(&mut out, layer);
    }
    push_floats(&mut out, &decoder.final_norm);
    push_floats(&mut out, &decoder.output_proj);
    Ok(out)
}

struct Cursor<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8]> {
        let end = self
            .position
            .checked_add(length)
            .ok_or_else(|| format_mismatch("sft decoder offset overflow"))?;
        let slice = self
            .bytes
            .get(self.position..end)
            .ok_or_else(|| format_mismatch("sft decoder truncated"))?;
        self.position = end;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32> {
        let chunk = self.take(4)?;
        let array: [u8; 4] = chunk
            .try_into()
            .map_err(|_| format_mismatch("sft decoder word"))?;
        Ok(u32::from_le_bytes(array))
    }

    fn dim(&mut self, limit: usize) -> Result<usize> {
        let value = usize::try_from(self.u32()?)
            .map_err(|_| format_mismatch("sft decoder dimension range"))?;
        if value > limit {
            return Err(format_mismatch("sft decoder dimension exceeds limit"));
        }
        Ok(value)
    }

    fn floats(&mut self, count: usize) -> Result<Vec<f32>> {
        let length = count
            .checked_mul(4)
            .ok_or_else(|| format_mismatch("sft decoder float count overflow"))?;
        let bytes = self.take(length)?;
        let mut out = Vec::with_capacity(count);
        for index in 0..count {
            let start = index * 4;
            let array: [u8; 4] = bytes
                .get(start..start + 4)
                .ok_or_else(|| format_mismatch("sft decoder float"))?
                .try_into()
                .map_err(|_| format_mismatch("sft decoder float"))?;
            out.push(f32::from_le_bytes(array));
        }
        Ok(out)
    }
}

fn read_layer(cursor: &mut Cursor<'_>, d_model: usize, ff_dim: usize) -> Result<LayerWeights> {
    let attn_norm = cursor.floats(d_model)?;
    let mlp_norm = cursor.floats(d_model)?;
    let wq = cursor.floats(d_model * d_model)?;
    let wk = cursor.floats(d_model * d_model)?;
    let wv = cursor.floats(d_model * d_model)?;
    let wo = cursor.floats(d_model * d_model)?;
    let w1 = cursor.floats(d_model * ff_dim)?;
    let w2 = cursor.floats(ff_dim * d_model)?;
    Ok(LayerWeights {
        attn_norm,
        mlp_norm,
        wq,
        wk,
        wv,
        wo,
        w1,
        w2,
    })
}

pub fn decode(bytes: &[u8]) -> Result<SftDecoder> {
    if bytes.get(..4) != Some(SFT_MAGIC.as_slice()) {
        return Err(format_mismatch("not an SFT2 payload"));
    }
    let mut cursor = Cursor {
        bytes,
        position: 4,
    };
    let d_model = cursor.dim(8192)?;
    let n_heads = cursor.dim(512)?;
    let n_layers = cursor.dim(128)?;
    let ff_dim = cursor.dim(65_536)?;
    let max_pos = cursor.dim(4096)?;
    let input_dim = cursor.dim(4096)?;
    let vocab = cursor.dim(1_000_000)?;
    if input_dim != INPUT_DIM || d_model == 0 || n_heads == 0 || n_layers == 0 || ff_dim == 0 {
        return Err(format_mismatch("sft decoder invalid dimensions"));
    }
    if d_model % n_heads != 0 || max_pos == 0 {
        return Err(format_mismatch("sft decoder head shape mismatch"));
    }
    let mut tokens = Vec::with_capacity(vocab);
    for _ in 0..vocab {
        tokens.push(cursor.u32()?);
    }
    let token_embed = cursor.floats(vocab * d_model)?;
    let pos_embed = cursor.floats(max_pos * d_model)?;
    let input_proj = cursor.floats(INPUT_DIM * d_model)?;
    let mut layers = Vec::with_capacity(n_layers);
    for _ in 0..n_layers {
        layers.push(read_layer(&mut cursor, d_model, ff_dim)?);
    }
    let final_norm = cursor.floats(d_model)?;
    let output_proj = cursor.floats(d_model * vocab)?;
    if cursor.position != bytes.len() {
        return Err(format_mismatch("sft decoder trailing bytes"));
    }
    Ok(SftDecoder {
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
    })
}
