use super::grammar::{AllowedToken, allowed_tokens};
use super::{Beam, DECODE_MAX_TOKENS, DecodeContext, Phase, axis_of};
use crate::brain_model_logits::full_token_logits;
use crate::brain_model_slice::CONTEXT_TOKEN_LIMIT;
use crate::compiler_axes::CompilerAxes;
use crate::decoder_guard::prefix_accepts;
use crate::spiking_attention::{KV_QUANTUM, hash_word};
use crate::{u32_to_usize, usize_to_u32};
use crate::verify_pool_types::CodeLanguage;

#[path = "neuro_agent_snn_contract.rs"]
mod contract;

fn score_piece(context: &DecodeContext<'_>, beam: &Beam, piece: &str) -> i64 {
    contract::score_piece(context, beam, piece)
}

fn score_token(
    context: &DecodeContext<'_>,
    beam: &Beam,
    logits: &[i64],
    candidate: AllowedToken,
    piece: &str,
    step: usize,
) -> i64 {
    let base = logits
        .get(u32_to_usize(candidate.id))
        .copied()
        .unwrap_or(0)
        .saturating_mul(4);
    let axis = axis_of(piece);
    let attention = i64::from(beam.kv.readout(0, axis, candidate.id))
        / i64::from(KV_QUANTUM.saturating_mul(2));
    let axes = i64::from(beam.axes.axis_readout(axis, candidate.id) & 63) / 4;
    let noise_seed = context.seed
        ^ hash_word(candidate.id ^ usize_to_u32(step).wrapping_mul(2_654_435_761));
    let noise = i64::from(hash_word(noise_seed) & 15);
    base.saturating_add(attention)
        .saturating_add(axes)
        .saturating_add(noise)
        .saturating_add(score_piece(context, beam, piece))
}

fn token_logits(context: &DecodeContext<'_>, beam: &mut Beam) -> Vec<i64> {
    let vocab = context.tokenizer.len();
    if let (Some(gpu), Some(mut cache)) = (context.token_logits, beam.logits.take()) {
        if cache.len() == vocab {
            let mut cached = beam.cached_tokens;
            let mut ok = true;
            while ok && cached < beam.tokens.len() {
                let Some(&token) = beam.tokens.get(cached) else {
                    break;
                };
                let position = cached;
                match gpu.token_logits(token, position) {
                    Ok(add) if add.len() == vocab => {
                        for (slot, delta) in cache.iter_mut().zip(add) {
                            *slot = slot.saturating_add(delta);
                        }
                        if position >= CONTEXT_TOKEN_LIMIT {
                            let expired_position = position.saturating_sub(CONTEXT_TOKEN_LIMIT);
                            let Some(&expired) = beam.tokens.get(expired_position) else {
                                ok = false;
                                break;
                            };
                            match gpu.token_logits(expired, expired_position) {
                                Ok(sub) if sub.len() == vocab => {
                                    for (slot, delta) in cache.iter_mut().zip(sub) {
                                        *slot = slot.saturating_sub(delta);
                                    }
                                }
                                _ => {
                                    ok = false;
                                    break;
                                }
                            }
                        }
                        cached = position.saturating_add(1);
                    }
                    _ => ok = false,
                }
            }
            if ok {
                beam.cached_tokens = cached;
                beam.logits = Some(cache.clone());
                return cache;
            }
        }
    }
    let values = full_token_logits(context.brain, &beam.tokens, vocab);
    beam.logits = Some(values.clone());
    beam.cached_tokens = beam.tokens.len();
    values
}

fn choose_candidate(context: &DecodeContext<'_>, beam: &mut Beam, step: usize) -> bool {
    let allowed = allowed_tokens(context, beam);
    if allowed.is_empty() {
        beam.phase = Phase::Done;
        return false;
    }
    let logits = token_logits(context, beam);
    let mut best: Option<(i64, AllowedToken, String)> = None;
    for candidate in allowed {
        let Some(piece) = context.tokenizer.token_str(candidate.id) else {
            continue;
        };
        if piece.is_empty() {
            continue;
        }
        let proposed = format!("{}{}", beam.text, piece);
        if !prefix_accepts(context.language, &proposed) {
            continue;
        }
        let score = score_token(context, beam, &logits, candidate, piece, step);
        let replace = best
            .as_ref()
            .is_none_or(|(best_score, _, _)| score > *best_score);
        if replace {
            best = Some((score, candidate, piece.to_owned()));
        }
    }
    let Some((_, candidate, piece)) = best else {
        beam.phase = Phase::Done;
        return false;
    };
    let was_expr = beam.phase == Phase::Expr;
    beam.tokens.push(candidate.id);
    beam.text.push_str(&piece);
    beam.axes.observe_text(&piece, candidate.id);
    let token_axis = axis_of(&piece);
    beam.kv
        .absorb(0, token_axis, candidate.id, usize_to_u32(step));
    if let Some(index) = candidate.param
        && let Some(flag) = beam.used.get_mut(index)
    {
        *flag = true;
    }
    if was_expr {
        beam.last_kind = candidate.kind;
    }
    beam.phase = match beam.phase {
        Phase::Header => Phase::Body,
        Phase::Body => {
            if piece.trim() == "return" {
                Phase::Expr
            } else {
                Phase::Done
            }
        }
        Phase::Expr => Phase::AfterOperand,
        Phase::AfterOperand => {
            if piece.trim() == "}" {
                Phase::Done
            } else {
                Phase::Expr
            }
        }
        Phase::Done => Phase::Done,
    };
    true
}

pub(super) fn decode_one(context: &DecodeContext<'_>) -> String {
    let kv = context.state.row(context.batch_index);
    let mut beam = Beam::new(
        context.prefix_tokens.to_vec(),
        context.prompt_text.to_owned(),
        context.contract,
        kv,
    );
    if let Some(values) = context.prefix_logits {
        if values.len() == context.tokenizer.len() {
            beam.logits = Some(values.to_vec());
            beam.cached_tokens = context.prefix_tokens.len();
        }
    }
    beam.axes = CompilerAxes::from_signature(context.prompt_text, context.task_text);
    for step in 0..DECODE_MAX_TOKENS {
        if beam.phase == Phase::Done || !choose_candidate(context, &mut beam, step) {
            break;
        }
    }
    let mut text = beam.text;
    if context.language == CodeLanguage::Rust {
        text = text.replace("return ", "    ");
    }
    if beam.phase != Phase::Done && !text.ends_with('}') {
        text.push_str("\n}\n");
    } else if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}
