use crate::native_model::NativeModel;
use crate::sft_dataset::SftExample;
use crate::sft_decoder::{SftDecoder, features};
use crate::sft_decoder_opt::{Buffers, Optimizer};
use std::collections::HashMap;

pub struct DecoderReport {
    pub loss_milli: i64,
    pub accuracy_milli: i64,
    pub steps: usize,
}

struct FitStats {
    loss: f64,
    correct: usize,
    steps: usize,
}

fn usize_to_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn rounded_milli(value: f64) -> i64 {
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

fn forward_token(
    decoder: &SftDecoder,
    base: &[f32],
    prev: usize,
    step: usize,
    buffers: &mut Buffers,
) {
    decoder.prepare_input(base, prev, step, &mut buffers.input);
    decoder.hidden(
        &buffers.input,
        &mut buffers.hidden,
        &mut buffers.logits,
        &mut buffers.probs,
    );
}

fn fit_example(
    decoder: &mut SftDecoder,
    optimizer: &mut Optimizer,
    base: &[f32],
    ids: &[u32],
    local: &HashMap<u32, usize>,
    buffers: &mut Buffers,
    stats: &mut FitStats,
) {
    let mut prev = decoder.start_row();
    for (step, id) in ids.iter().enumerate() {
        let Some(&target) = local.get(id) else {
            break;
        };
        forward_token(decoder, base, prev, step, buffers);
        let probability = buffers.probs.get(target).copied().unwrap_or(0.0);
        stats.loss += -f64::from(probability.max(1.0e-9)).ln();
        let mut best = 0_usize;
        let mut best_value = f32::NEG_INFINITY;
        for (index, value) in buffers.probs.iter().enumerate() {
            if *value > best_value {
                best_value = *value;
                best = index;
            }
        }
        if best == target {
            stats.correct += 1;
        }
        stats.steps += 1;
        optimizer.update(decoder, prev, target, buffers);
        prev = target;
    }
}

pub fn fit_decoder(
    model: &NativeModel,
    examples: &[SftExample],
    epochs: usize,
) -> (SftDecoder, DecoderReport) {
    let stop = stop_token(model);
    let tokens = collect_vocab(model, examples, stop);
    let mut decoder = SftDecoder::new(tokens);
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
    let mut buffers = Buffers::new(decoder.vocab_len());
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
            let ids = response_ids(model, example, stop);
            fit_example(
                &mut decoder,
                &mut optimizer,
                &base,
                &ids,
                &local,
                &mut buffers,
                &mut stats,
            );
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
