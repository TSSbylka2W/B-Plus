use crate::native_model::NativeModel;
use crate::sft_dataset::SftExample;
use crate::sft_decoder::{SftDecoder, features};
use crate::sft_decoder_opt::{Grads, LABEL_SMOOTHING, Optimizer};
use crate::sft_decoder_seq::SeqCache;
use std::collections::HashMap;

pub struct DecoderReport {
    pub loss_milli: i64,
    pub accuracy_milli: i64,
    pub steps: usize,
}

pub struct FitStats {
    pub loss: f64,
    pub correct: usize,
    pub steps: usize,
}

pub fn usize_to_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

pub fn rounded_milli(value: f64) -> i64 {
    if value.is_finite() {
        format!("{value:.0}").parse::<i64>().unwrap_or(0)
    } else {
        0
    }
}

fn stop_token(model: &NativeModel) -> Option<u32> {
    model.im_end_id.or(model.eos_id)
}

fn response_ids(model: &NativeModel, example: &SftExample, stop: Option<u32>) -> Vec<u32> {
    let mut ids = model.encode_text(&example.assistant);
    if let Some(end) = stop
        && ids.last().copied() != Some(end)
    {
        ids.push(end);
    }
    ids
}

fn collect_vocab(model: &NativeModel, examples: &[SftExample], stop: Option<u32>) -> Vec<u32> {
    let mut tokens = Vec::new();
    for example in examples {
        for id in response_ids(model, example, stop) {
            if !tokens.contains(&id) {
                tokens.push(id);
            }
        }
    }
    if let Some(end) = stop
        && !tokens.contains(&end)
    {
        tokens.push(end);
    }
    tokens.sort_unstable();
    tokens
}

pub fn loss_and_grad(cache: &SeqCache, ids: &[usize], stats: &mut FitStats) -> Vec<f32> {
    let rows = cache.t;
    let vocab = cache.probs.len().checked_div(rows).unwrap_or(0);
    let mut dlogits = vec![0.0_f32; rows.saturating_mul(vocab)];
    if vocab == 0 {
        return dlogits;
    }
    let count = crate::liquid_time::u32_to_f32(crate::usize_to_u32(vocab)).max(1.0);
    let tail = LABEL_SMOOTHING / count;
    let target_mass = 1.0 - LABEL_SMOOTHING + tail;
    for (row, &target) in ids.iter().take(rows).enumerate() {
        let offset = row * vocab;
        let probs = &cache.probs[offset..offset + vocab];
        let mut best = 0_usize;
        let mut best_value = f32::NEG_INFINITY;
        for (index, value) in probs.iter().enumerate() {
            let expected = if index == target { target_mass } else { tail };
            let safe = value.max(1.0e-9);
            stats.loss -= f64::from(expected * safe.ln());
            if *value > best_value {
                best_value = *value;
                best = index;
            }
            dlogits[offset + index] = *value - expected;
        }
        if best == target {
            stats.correct += 1;
        }
        stats.steps += 1;
    }
    dlogits
}

fn initial_decoder(model: &NativeModel, tokens: &[u32]) -> SftDecoder {
    if let Some(existing) = model.sft_decoder.as_ref()
        && tokens.iter().all(|token| existing.local_of(*token).is_some())
    {
        return existing.clone();
    }
    SftDecoder::new(tokens.to_vec())
}

pub fn fit_decoder(
    model: &NativeModel,
    examples: &[SftExample],
    epochs: usize,
) -> (SftDecoder, DecoderReport) {
    crate::configure_compute_threads();
    let stop = stop_token(model);
    let tokens = collect_vocab(model, examples, stop);
    let mut decoder = initial_decoder(model, &tokens);
    let mut report = DecoderReport {
        loss_milli: 0,
        accuracy_milli: 0,
        steps: 0,
    };
    if examples.is_empty() || epochs == 0 || decoder.vocab_len() == 0 {
        return (decoder, report);
    }
    let local: HashMap<u32, usize> = decoder
        .tokens
        .iter()
        .enumerate()
        .map(|(index, token)| (*token, index))
        .collect();
    let mut optimizer = Optimizer::new(&decoder);
    let mut grads = Grads::zeros(&decoder);
    let mut stats = FitStats {
        loss: 0.0,
        correct: 0,
        steps: 0,
    };
    for _ in 0..epochs {
        for example in examples {
            let base = features(
                &example.system,
                &example.user,
                &example.state,
                example.tempo,
                example.playful_reproach,
            );
            let ids: Vec<usize> = response_ids(model, example, stop)
                .iter()
                .filter_map(|token| local.get(token).copied())
                .take(decoder.max_pos)
                .collect();
            if ids.is_empty() {
                continue;
            }
            let cache = crate::sft_decoder_seq::forward(&decoder, &base, &ids);
            let dlogits = loss_and_grad(&cache, &ids, &mut stats);
            crate::sft_decoder_seq_bwd::backward(
                &decoder,
                &cache,
                &ids,
                &base,
                &dlogits,
                &mut grads,
            );
            optimizer.update(&mut decoder, &grads);
            grads.clear();
        }
    }
    if stats.steps > 0 {
        report.steps = stats.steps;
        let steps = usize_to_f64(stats.steps);
        let loss = stats.loss / steps;
        report.loss_milli = rounded_milli(loss * 1000.0);
        let accuracy = usize_to_f64(stats.correct) / steps;
        report.accuracy_milli = rounded_milli(accuracy * 1000.0);
    }
    (decoder, report)
}
