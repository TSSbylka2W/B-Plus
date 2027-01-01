use crate::sft_decoder::SftDecoder;
use crate::sft_decoder_math::fill_uniform;

impl SftDecoder {
    pub fn grow_tokens(&mut self, required: &[u32]) {
        let mut missing: Vec<u32> = Vec::new();
        for token in required {
            if !self.tokens.contains(token) && !missing.contains(token) {
                missing.push(*token);
            }
        }
        if missing.is_empty() {
            return;
        }
        let old_vocab = self.tokens.len();
        let dim = self.d_model;
        let new_vocab = old_vocab.saturating_add(missing.len());
        let fresh_embed_len = missing.len().saturating_mul(dim);
        let mut fresh_embed = vec![0.0_f32; fresh_embed_len];
        fill_uniform(&mut fresh_embed, 0x9E37_79B9, 0.02);
        let mut embed = vec![0.0_f32; new_vocab.saturating_mul(dim)];
        let old_embed_len = self.token_embed.len().min(old_vocab.saturating_mul(dim));
        if let Some(target) = embed.get_mut(..old_embed_len)
            && let Some(source) = self.token_embed.get(..old_embed_len)
        {
            target.copy_from_slice(source);
        }
        let embed_tail = old_vocab.saturating_mul(dim);
        if let Some(target) = embed.get_mut(embed_tail..new_vocab.saturating_mul(dim))
            && let Some(source) = fresh_embed.get(..fresh_embed_len)
        {
            target.copy_from_slice(source);
        }
        let mut fresh_proj = vec![0.0_f32; dim.saturating_mul(missing.len())];
        fill_uniform(&mut fresh_proj, 0xC2B2_AE35, 0.02);
        let mut proj = vec![0.0_f32; dim.saturating_mul(new_vocab)];
        if old_vocab > 0 && self.output_proj.len() >= dim.saturating_mul(old_vocab) {
            for row in 0..dim {
                let old_start = row.saturating_mul(old_vocab);
                let new_start = row.saturating_mul(new_vocab);
                if let Some(source) = self
                    .output_proj
                    .get(old_start..old_start.saturating_add(old_vocab))
                    && let Some(target) =
                        proj.get_mut(new_start..new_start.saturating_add(old_vocab))
                {
                    target.copy_from_slice(source);
                }
                let fresh_start = row.saturating_mul(missing.len());
                let tail_start = new_start.saturating_add(old_vocab);
                if let Some(source) =
                    fresh_proj.get(fresh_start..fresh_start.saturating_add(missing.len()))
                    && let Some(target) =
                        proj.get_mut(tail_start..tail_start.saturating_add(missing.len()))
                {
                    target.copy_from_slice(source);
                }
            }
        }
        self.token_embed = embed;
        self.output_proj = proj;
        self.tokens.extend(missing);
    }
}

#[cfg(test)]
mod tests {
    use crate::sft_decoder::SftDecoder;

    #[test]
    fn grow_tokens_preserves_existing_weights() {
        let mut decoder = SftDecoder::new(vec![1, 2]);
        let dim = decoder.d_model;
        let before_embed = decoder.token_embed[..dim].to_vec();
        let before_proj_row = decoder.output_proj[..2].to_vec();
        let before_row1 = decoder.output_proj[2..4].to_vec();
        decoder.grow_tokens(&[2, 3]);
        assert_eq!(decoder.tokens, vec![1, 2, 3]);
        assert_eq!(decoder.token_embed.len(), 3 * dim);
        assert_eq!(decoder.output_proj.len(), dim * 3);
        assert_eq!(decoder.token_embed[..dim], before_embed[..]);
        assert_eq!(decoder.output_proj[..2], before_proj_row[..]);
        assert_eq!(decoder.output_proj[3..5], before_row1[..]);
        decoder.grow_tokens(&[3]);
        assert_eq!(decoder.tokens, vec![1, 2, 3]);
    }
}
