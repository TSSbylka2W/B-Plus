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

pub(super) const REPETITION_WINDOW: usize = 16;
const REPETITION_FACTOR_MILLI: i64 = 400;
const REPETITION_EXTRA_PENALTY: i64 = 96;

pub(super) fn triple_repeat(tokens: &[u32], candidate: u32) -> bool {
    let len = tokens.len();
    len >= 2
        && tokens.get(len - 1) == Some(&candidate)
        && tokens.get(len - 2) == Some(&candidate)
}

pub(super) fn repetition_penalty(score: i64, tokens: &[u32], candidate: u32) -> i64 {
    let start = tokens.len().saturating_sub(REPETITION_WINDOW);
    let Some(window) = tokens.get(start..) else {
        return score;
    };
    let count = window.iter().filter(|&&token| token == candidate).count();
    if count == 0 {
        return score;
    }
    let occurrences = i64::try_from(count).unwrap_or(1);
    let factor = 1000_i64.saturating_add(REPETITION_FACTOR_MILLI.saturating_mul(occurrences));
    let scaled = if score > 0 {
        score.saturating_mul(1000) / factor
    } else {
        score.saturating_mul(factor) / 1000
    };
    scaled.saturating_sub(REPETITION_EXTRA_PENALTY.saturating_mul(occurrences))
}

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
    let base = repetition_penalty(base, beam.generated(), candidate.id);
    let axis = axis_of(piece);
    let attention = i64::from(beam.kv.readout(0, axis, candidate.id))
        / i64::from(KV_QUANTUM.saturating_mul(2));
    let axis_score = i64::from(beam.axes.axis_readout(axis, candidate.id) & 63) / 4;
    let noise_seed = context
        .seed
        .wrapping_add(usize_to_u32(context.batch_index).wrapping_mul(0x85eb_ca6b))
        ^ hash_word(candidate.id ^ usize_to_u32(step).wrapping_mul(2_654_435_761));
    let noise = i64::from(hash_word(noise_seed) & 127);
    base.saturating_add(attention)
        .saturating_add(axis_score)
        .saturating_add(noise)
        .saturating_add(score_piece(context, beam, piece))
}

fn token_logits(context: &DecodeContext<'_>, beam: &mut Beam) -> Vec<i64> {
    let vocab = context.tokenizer.len();
    if let (Some(gpu), Some(mut cache)) = (context.token_logits, beam.logits.take())
        && cache.len() == vocab {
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
    let values = full_token_logits(context.brain, &beam.tokens, vocab);
    beam.logits = Some(values.clone());
    beam.cached_tokens = beam.tokens.len();
    values
}

fn sampled_penalty(context: &DecodeContext<'_>, candidate: AllowedToken, step: usize, spread: i64) -> i64 {
    let lane = usize_to_u32(context.batch_index);
    let seed = context
        .seed
        .wrapping_add(lane.wrapping_mul(0x85eb_ca6b))
        .wrapping_add(usize_to_u32(step).wrapping_mul(0x9e37_79b9));
    let unit = i64::from(hash_word(seed ^ candidate.id) & 0xFFFF);
    let temperature = if context.temperature_milli > 0 {
        spread.saturating_mul(context.temperature_milli) / 1000
    } else {
        (spread / 4).clamp(1, 512)
    };
    unit.saturating_sub(32_768).saturating_mul(temperature) / 32_768
}

fn choose_candidate(context: &DecodeContext<'_>, beam: &mut Beam, step: usize) -> bool {
    let logits = token_logits(context, beam);
    choose_with_logits(context, beam, &logits, step)
}

pub(super) fn choose_with_logits(
    context: &DecodeContext<'_>,
    beam: &mut Beam,
    logits: &[i64],
    step: usize,
) -> bool {
    let allowed = allowed_tokens(context, beam);
    if allowed.is_empty() {
        beam.phase = Phase::Done;
        return false;
    }
    let license = crate::logical_license::LicenseState::from_signature(context.prompt_text);
    let mut options: Vec<(i64, AllowedToken, String)> = Vec::new();
    for candidate in allowed {
        if triple_repeat(beam.generated(), candidate.id) {
            continue;
        }
        let Some(piece) = context.tokenizer.token_str(candidate.id) else {
            continue;
        };
        if piece.is_empty() || !license.permits(&beam.text, piece) {
            continue;
        }
        let proposed = format!("{}{}", beam.text, piece);
        if !prefix_accepts(context.language, &proposed) {
            continue;
        }
        let score = score_token(context, beam, logits, candidate, piece, step);
        options.push((score, candidate, piece.to_owned()));
    }
    if options.is_empty() {
        beam.phase = Phase::Done;
        return false;
    }
    let best = options.iter().map(|item| item.0).max().unwrap_or(0);
    let worst = options.iter().map(|item| item.0).min().unwrap_or(best);
    let spread = best.saturating_sub(worst);
    let mut chosen: Option<(i64, AllowedToken, String)> = None;
    for (score, candidate, piece) in options {
        let key = score.saturating_add(sampled_penalty(context, candidate, step, spread));
        let replace = chosen
            .as_ref()
            .is_none_or(|(best_key, _, _)| key > *best_key);
        if replace {
            chosen = Some((key, candidate, piece));
        }
    }
    let Some((_, candidate, piece)) = chosen else {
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
    if let Some(values) = context.prefix_logits
        && values.len() == context.tokenizer.len() {
            beam.logits = Some(values.to_vec());
            beam.cached_tokens = context.prefix_tokens.len();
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
