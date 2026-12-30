pub use crate::phase1_types::{
    DEFAULT_CONTEXT_TOKENS, DEFAULT_MAX_DOCS, DEFAULT_MAX_SAMPLES, DEFAULT_NEURONS,
    DEFAULT_TICKS, Phase1Config, Phase1Report, SAMPLE_DRIVE, TARGET_SPIKES, load_weights,
    save_weights, shape_for_neurons, weights_path,
};
use crate::brain_model::{BrainModel, BrainShape};
use crate::code_tokenizer::CodeTokenizer;
use crate::corpus_code::{CodeCorpus, load_code_corpus_with_extra};
use crate::gpu_brain::{BrainOp, train_brain};
use crate::snn_trainer::SnnTrainer;
use crate::verify_pool_types::CodeLanguage;
use crate::{NeuroError, Result, u32_to_usize};
use std::path::{Path, PathBuf};
use std::time::Instant;

const PHASE1_LR_MILLI: i32 = 512;

struct Sample {
    context: Vec<u32>,
    target: u32,
}

#[derive(Clone, Debug, Default)]
struct CorpusSummary {
    docs: usize,
    rust_docs: usize,
    bplus_docs: usize,
    rustup_docs: usize,
    generated_docs: usize,
    tokens: usize,
}

fn token_windows(tokenizer: &CodeTokenizer, source: &str, window: usize) -> Vec<Sample> {
    let ids = tokenizer.encode(source);
    if ids.len() <= window {
        return Vec::new();
    }
    let stride = (ids.len() / 4).max(1);
    let mut out = Vec::new();
    let mut position = 0_usize;
    while position + window < ids.len() && out.len() < 8 {
        let Some(context) = ids.get(position..position + window) else {
            break;
        };
        let Some(&target) = ids.get(position + window) else {
            break;
        };
        out.push(Sample {
            context: context.to_vec(),
            target,
        });
        position = position.saturating_add(stride);
    }
    out
}

fn collect_samples(
    corpus: &CodeCorpus,
    tokenizer: &CodeTokenizer,
    config: &Phase1Config,
) -> (Vec<Sample>, CorpusSummary) {
    let mut samples = Vec::new();
    let mut summary = CorpusSummary::default();
    let doc_limit = config.max_docs.min(corpus.docs.len());
    let quota = (config.max_samples / doc_limit.max(1)).clamp(1, 8);
    for doc in corpus.docs.iter().take(doc_limit) {
        summary.docs = summary.docs.saturating_add(1);
        if doc.language == CodeLanguage::Rust {
            summary.rust_docs = summary.rust_docs.saturating_add(1);
            if doc.path.starts_with("rustup/") {
                summary.rustup_docs = summary.rustup_docs.saturating_add(1);
            }
        } else {
            summary.bplus_docs = summary.bplus_docs.saturating_add(1);
            if doc.path.starts_with("corpus/generated/") {
                summary.generated_docs = summary.generated_docs.saturating_add(1);
            }
        }
        summary.tokens = summary
            .tokens
            .saturating_add(tokenizer.encode(&doc.source).len());
        for sample in token_windows(tokenizer, &doc.source, config.context_tokens)
            .into_iter()
            .take(quota)
        {
            if samples.len() >= config.max_samples {
                break;
            }
            samples.push(sample);
        }
    }
    (samples, summary)
}

fn build_ops(samples: &[Sample], shape: &BrainShape) -> Vec<BrainOp> {
    let neurons = shape.neurons;
    let cells = shape.layer_len();
    let delta = (PHASE1_LR_MILLI / 100).clamp(1, 8);
    let mut ops = Vec::with_capacity(
        samples
            .len()
            .saturating_mul(shape.layers)
            .saturating_mul(8),
    );
    for sample in samples {
        let post = u32_to_usize(sample.target) % neurons;
        for layer in 0..shape.layers {
            for (position, &token) in sample.context.iter().enumerate() {
                let pre = (u32_to_usize(token).wrapping_add(position)) % neurons;
                let index = pre.saturating_mul(neurons).saturating_add(post);
                if index < cells {
                    ops.push(BrainOp { layer, index, delta });
                }
            }
        }
    }
    ops
}

fn active_ratio(spikes: u32, samples: usize, neurons: usize, ticks: usize) -> u32 {
    let denominator = samples
        .saturating_mul(neurons)
        .saturating_mul(ticks)
        .max(1);
    let scaled = u64::from(spikes).saturating_mul(1_000_000);
    u32::try_from(scaled / u64::try_from(denominator).unwrap_or(1)).unwrap_or(u32::MAX)
}

pub fn train_phase1_with_extra(
    root: &Path,
    config: &Phase1Config,
    extras: &[PathBuf],
) -> Result<Phase1Report> {
    config.validate()?;
    let started = Instant::now();
    let corpus = load_code_corpus_with_extra(root, extras)?;
    let tokenizer = CodeTokenizer::seeded();
    let (samples, summary) = collect_samples(&corpus, &tokenizer, config);
    if samples.is_empty() {
        return Err(NeuroError::Model(
            "phase1 corpus produced no training samples".to_owned(),
        ));
    }
    let shape = shape_for_neurons(config.neurons)?;
    let mut model = match BrainModel::load_for_root(root) {
        Ok(existing) if existing.shape == shape => existing,
        _ => BrainModel::new(shape)?,
    };
    let ops = build_ops(&samples, &shape);
    let trained = train_brain(&mut model, &ops);
    let saved_weights = model.save_for_root(root)?;
    let active_ppm = active_ratio(
        trained.spikes,
        samples.len(),
        shape.neurons,
        config.ticks,
    );
    let eligibility_peak = i32::try_from(trained.ops.min(i32::MAX as usize)).unwrap_or(i32::MAX);
    Ok(Phase1Report {
        docs: summary.docs,
        rust_docs: summary.rust_docs,
        bplus_docs: summary.bplus_docs,
        rustup_docs: summary.rustup_docs,
        generated_docs: summary.generated_docs,
        layers: shape.layers,
        params: shape.params(),
        tokens: summary.tokens,
        samples: samples.len(),
        updates: trained.updates,
        total_spikes: trained.spikes,
        active_ratio_ppm: active_ppm,
        eligibility_peak,
        backend: trained.backend,
        saved_weights,
        elapsed_ms: started.elapsed().as_millis(),
    })
}

pub fn train_phase1(root: &Path, config: &Phase1Config) -> Result<Phase1Report> {
    train_phase1_with_extra(root, config, &[])
}

pub fn select_next_token(
    trainer: &SnnTrainer,
    context_tokens: &[u32],
    candidates: &[u32],
) -> Vec<u32> {
    let neurons = trainer.neurons;
    if neurons == 0 || candidates.is_empty() {
        return Vec::new();
    }
    let mut scores: Vec<(u32, i32)> = candidates
        .iter()
        .map(|&token| {
            let slot = u32_to_usize(token) % neurons;
            let mut score = 0_i32;
            for &context in context_tokens {
                let source = u32_to_usize(context) % neurons;
                let weight = trainer
                    .weights()
                    .get(source.saturating_mul(neurons).saturating_add(slot))
                    .copied()
                    .unwrap_or(0);
                score = score.saturating_add(i32::from(weight));
            }
            (token, score)
        })
        .collect();
    scores.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    scores.into_iter().map(|(token, _)| token).collect()
}

#[cfg(test)]
#[path = "phase1_tests.rs"]
mod tests;
