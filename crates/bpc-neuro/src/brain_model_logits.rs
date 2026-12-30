use crate::brain_model::BrainModel;
use crate::brain_model_slice::CONTEXT_TOKEN_LIMIT;
use crate::u32_to_usize;

pub fn full_token_logits(model: &BrainModel, context_tokens: &[u32], vocab: usize) -> Vec<i64> {
    let neurons = model.shape.neurons;
    let mut logits = vec![0_i64; vocab];
    if neurons == 0 || vocab == 0 || context_tokens.is_empty() {
        return logits;
    }
    let layers = model.response_layers();
    let start = context_tokens.len().saturating_sub(CONTEXT_TOKEN_LIMIT);
    for layer in layers {
        let base = layer.saturating_mul(neurons).saturating_mul(neurons);
        for (offset, &token) in context_tokens.iter().enumerate().skip(start) {
            let pre = (u32_to_usize(token).wrapping_add(offset)) % neurons;
            let row_start = base.saturating_add(pre.saturating_mul(neurons));
            let Some(row) = model
                .weights
                .get(row_start..row_start.saturating_add(neurons))
            else {
                continue;
            };
            for (index, slot) in logits.iter_mut().enumerate() {
                let post = index % neurons;
                if let Some(&weight) = row.get(post) {
                    *slot = slot.saturating_add(i64::from(weight));
                }
            }
        }
    }
    logits
}
