use crate::brain_distill_eval::LogitSource;

pub struct RolloutRows {
    pub flat: Vec<i32>,
    pub spans: Vec<(usize, usize)>,
}

pub fn rollout_batch(
    source: &LogitSource<'_>,
    prompt_tokens: &[u32],
    token_lists: &[Vec<u32>],
    vocab: usize,
) -> (Vec<i64>, RolloutRows) {
    if let LogitSource::Gpu(gpu) = source
        && let Ok(base) = gpu.logits(prompt_tokens)
        && let Ok((flat, spans)) = gpu.rows_i32_for_lists(prompt_tokens.len(), token_lists)
    {
        return (base, RolloutRows { flat, spans });
    }
    let base = source.base(prompt_tokens, vocab);
    let mut flat: Vec<i32> = Vec::new();
    let mut spans: Vec<(usize, usize)> = Vec::with_capacity(token_lists.len());
    for tokens in token_lists {
        let begin = flat.len() / vocab.max(1);
        for row in source.rows_for(tokens, prompt_tokens.len(), vocab) {
            for index in 0..vocab {
                let value = row.get(index).copied().unwrap_or(0);
                flat.push(
                    i32::try_from(value)
                        .unwrap_or(if value < 0 { i32::MIN } else { i32::MAX }),
                );
            }
        }
        spans.push((begin, flat.len() / vocab.max(1)));
    }
    (base, RolloutRows { flat, spans })
}
