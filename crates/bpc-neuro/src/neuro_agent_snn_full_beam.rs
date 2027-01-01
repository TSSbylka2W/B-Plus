use super::full::{
    FullDecode, GenState, advance_state, complete_source, pick_result, token_noise, usable_piece,
};
use super::step::{repetition_penalty, triple_repeat};
use crate::decoder_guard::prefix_accepts;
use crate::usize_to_u32;

pub(super) fn candidate_tokens(
    ctx: &FullDecode<'_>,
    state: &GenState,
    temperature: i64,
    want: usize,
) -> Vec<(u32, String, i64)> {
    let recent = state.generated();
    let mut ranked: Vec<(i64, u32)> = Vec::with_capacity(ctx.view.vocab);
    for id in 0..ctx.view.vocab {
        let token = usize_to_u32(id);
        if usable_piece(ctx.tokenizer, token).is_none() || triple_repeat(recent, token) {
            continue;
        }
        let raw = state.logits.get(id).copied().unwrap_or(0).saturating_mul(4);
        let adjusted = repetition_penalty(raw, recent, token);
        let noisy = adjusted.saturating_add(token_noise(ctx.seed, state.steps, token, temperature));
        ranked.push((noisy, token));
    }
    ranked.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    let mut out = Vec::with_capacity(want);
    for (score, token) in ranked {
        if out.len() >= want {
            break;
        }
        let Some(piece) = usable_piece(ctx.tokenizer, token) else {
            continue;
        };
        if !state.text.contains('{') {
            let trimmed = piece.trim_start();
            let Some(open) = trimmed.find('{') else {
                continue;
            };
            if !trimmed.get(..open).unwrap_or("").trim().is_empty() {
                continue;
            }
        }
        if !state.text.starts_with(ctx.header) {
            continue;
        }
        let proposed = format!("{}{}", state.text, piece);
        if !prefix_accepts(ctx.language, &proposed) {
            continue;
        }
        out.push((token, piece.to_owned(), score));
    }
    out
}

pub(super) fn beam_decode(
    ctx: &FullDecode<'_>,
    initial: GenState,
    width: usize,
    max_tokens: usize,
    temperature: i64,
) -> String {
    let width = width.max(1);
    let mut states = vec![initial];
    let mut finished: Vec<GenState> = Vec::new();
    for _ in 0..max_tokens {
        let mut pool: Vec<GenState> = Vec::new();
        let mut pending = 0_usize;
        for state in &states {
            if complete_source(&state.text, ctx.signature) {
                finished.push(state.clone());
                continue;
            }
            pending = pending.saturating_add(1);
            let candidates = candidate_tokens(ctx, state, temperature, width);
            for (token, piece, gain) in candidates {
                let mut next = state.clone();
                advance_state(&ctx.view, &mut next, token, &piece, gain);
                if complete_source(&next.text, ctx.signature) {
                    finished.push(next);
                } else {
                    pool.push(next);
                }
            }
        }
        if pending == 0 || pool.is_empty() {
            break;
        }
        pool.sort_by(|left, right| {
            right
                .score
                .cmp(&left.score)
                .then_with(|| right.steps.cmp(&left.steps))
        });
        pool.truncate(width);
        states = pool;
    }
    let mut all = finished;
    all.extend(states);
    pick_result(all, ctx.signature)
}
