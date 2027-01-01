use crate::native_model::NativeModel;
use crate::sft_decoder::{INPUT_DIM, SftDecoder};
use crate::sft_decoder_opt::{Grads, Optimizer};
use crate::sft_decoder_train::{FitStats, loss_and_grad, rounded_milli, usize_to_f64};
use crate::{Result, configure_compute_threads};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const TEXT_EXTENSIONS: &[&str] = &["txt", "md", "text", "utf8", "rs", "toml", "bplus"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PretrainReport {
    pub files: usize,
    pub bytes: usize,
    pub corpus_tokens: usize,
    pub kept_tokens: usize,
    pub vocab_size: usize,
    pub windows: usize,
    pub updates: usize,
    pub steps: usize,
    pub loss_milli: i64,
    pub accuracy_milli: i64,
    pub before_milli: i64,
    pub after_milli: i64,
}

fn is_text_file(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
        return false;
    };
    let lowered = extension.to_ascii_lowercase();
    TEXT_EXTENSIONS.contains(&lowered.as_str())
}

pub fn collect_text_files(path: &Path) -> Vec<PathBuf> {
    collect_files(path)
}

fn collect_files(path: &Path) -> Vec<PathBuf> {
    if path.is_file() {
        return vec![path.to_path_buf()];
    }
    let mut out = Vec::new();
    let mut stack = vec![path.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let next = entry.path();
            if next.is_dir() {
                stack.push(next);
            } else if next.is_file() && is_text_file(&next) {
                out.push(next);
            }
        }
    }
    out.sort();
    out
}

fn read_corpus(files: &[PathBuf], max_bytes: usize) -> (Vec<String>, usize) {
    let mut texts = Vec::new();
    let mut total = 0_usize;
    for file in files {
        if total >= max_bytes {
            break;
        }
        let Ok(bytes) = fs::read(file) else {
            continue;
        };
        let remaining = max_bytes.saturating_sub(total);
        let chunk = if bytes.len() > remaining {
            &bytes[..remaining]
        } else {
            &bytes[..]
        };
        total = total.saturating_add(chunk.len());
        let text = String::from_utf8_lossy(chunk).into_owned();
        if !text.trim().is_empty() {
            texts.push(text);
        }
    }
    (texts, total)
}

pub(crate) fn push_unique(tokens: &mut Vec<u32>, id: u32) {
    if !tokens.contains(&id) {
        tokens.push(id);
    }
}

fn sft_tokens(model: &NativeModel) -> Vec<u32> {
    let mut tokens = Vec::new();
    for example in crate::sft_dataset::generate(usize::MAX) {
        for id in model.encode_text(&example.assistant) {
            push_unique(&mut tokens, id);
        }
    }
    if let Some(end) = model.im_end_id.or(model.eos_id) {
        push_unique(&mut tokens, end);
    }
    tokens
}

pub(crate) fn frequent_tokens(encoded: &[Vec<u32>], limit: usize) -> Vec<u32> {
    let mut counts: HashMap<u32, usize> = HashMap::new();
    for seq in encoded {
        for id in seq {
            let entry = counts.entry(*id).or_insert(0);
            *entry = entry.saturating_add(1);
        }
    }
    let mut ranked: Vec<(u32, usize)> = counts.into_iter().collect();
    ranked.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
    ranked.into_iter().take(limit).map(|(id, _)| id).collect()
}

fn open_decoder(model: &NativeModel, required: &[u32]) -> SftDecoder {
    if let Some(existing) = model.sft_decoder.as_ref() {
        let mut grown = existing.clone();
        grown.grow_tokens(required);
        return grown;
    }
    SftDecoder::new(required.to_vec())
}

fn flush_run(run: &mut Vec<usize>, windows: &mut Vec<Vec<usize>>) {
    if run.len() >= 2 {
        windows.push(std::mem::take(run));
    } else {
        run.clear();
    }
}

pub(crate) fn build_windows(
    encoded: &[Vec<u32>],
    local: &HashMap<u32, usize>,
    max_len: usize,
) -> Vec<Vec<usize>> {
    let mut windows = Vec::new();
    let mut run: Vec<usize> = Vec::with_capacity(max_len);
    for seq in encoded {
        for id in seq {
            if let Some(index) = local.get(id).copied() {
                run.push(index);
                if run.len() >= max_len {
                    flush_run(&mut run, &mut windows);
                }
            } else {
                flush_run(&mut run, &mut windows);
            }
        }
        flush_run(&mut run, &mut windows);
    }
    windows
}

fn eval_loss(decoder: &SftDecoder, base: &[f32], ids: &[usize]) -> i64 {
    let cache = crate::sft_decoder_seq::forward(decoder, base, ids);
    let mut stats = FitStats {
        loss: 0.0,
        correct: 0,
        steps: 0,
    };
    let _ = loss_and_grad(&cache, ids, &mut stats);
    if stats.steps == 0 {
        return 0;
    }
    let count = usize_to_f64(stats.steps);
    rounded_milli(stats.loss / count * 1000.0)
}

fn train_windows(
    decoder: &mut SftDecoder,
    base: &[f32],
    windows: &[Vec<usize>],
    steps: usize,
    report: &mut PretrainReport,
) {
    report.before_milli = eval_loss(decoder, base, &windows[0]);
    let mut optimizer = Optimizer::new(decoder);
    let mut grads = Grads::zeros(decoder);
    let mut stats = FitStats {
        loss: 0.0,
        correct: 0,
        steps: 0,
    };
    for step in 0..steps {
        let ids = &windows[step % windows.len()];
        let cache = crate::sft_decoder_seq::forward(decoder, base, ids);
        let dlogits = loss_and_grad(&cache, ids, &mut stats);
        crate::sft_decoder_seq_bwd::backward(decoder, &cache, ids, base, &dlogits, &mut grads);
        optimizer.update(decoder, &grads);
        grads.clear();
    }
    report.after_milli = eval_loss(decoder, base, &windows[0]);
    if stats.steps > 0 {
        report.steps = stats.steps;
        let count = usize_to_f64(stats.steps);
        report.loss_milli = rounded_milli(stats.loss / count * 1000.0);
        report.accuracy_milli = rounded_milli(usize_to_f64(stats.correct) / count * 1000.0);
    }
}

pub fn pretrain_loaded(
    model: &mut NativeModel,
    texts: &[String],
    files: usize,
    bytes: usize,
    vocab_limit: usize,
    steps: usize,
) -> PretrainReport {
    configure_compute_threads();
    let mut vocab_tokens = sft_tokens(model);
    let encoded: Vec<Vec<u32>> = texts
        .iter()
        .map(|text| model.encode_text(text))
        .collect();
    let corpus_tokens: usize = encoded.iter().map(Vec::len).sum();
    for id in frequent_tokens(&encoded, vocab_limit) {
        push_unique(&mut vocab_tokens, id);
    }
    vocab_tokens.sort_unstable();
    let mut decoder = open_decoder(model, &vocab_tokens);
    let local: HashMap<u32, usize> = decoder
        .tokens
        .iter()
        .enumerate()
        .map(|(index, token)| (*token, index))
        .collect();
    let windows = build_windows(&encoded, &local, decoder.max_pos.max(2));
    let kept_tokens: usize = windows.iter().map(Vec::len).sum();
    let mut report = PretrainReport {
        files,
        bytes,
        corpus_tokens,
        kept_tokens,
        vocab_size: decoder.vocab_len(),
        windows: windows.len(),
        ..PretrainReport::default()
    };
    if windows.is_empty() || steps == 0 {
        return report;
    }
    let base = vec![0.0_f32; INPUT_DIM];
    report.updates = steps;
    train_windows(&mut decoder, &base, &windows, steps, &mut report);
    model.sft_decoder = Some(decoder);
    report
}

pub fn pretrain_file(
    model_path: &Path,
    corpus_path: &Path,
    max_bytes: usize,
    steps: usize,
    vocab_limit: usize,
) -> Result<PretrainReport> {
    let mut model = crate::native_sft::load_model(model_path)?;
    let files = collect_files(corpus_path);
    let (texts, bytes) = read_corpus(&files, max_bytes);
    let report = pretrain_loaded(&mut model, &texts, texts.len(), bytes, vocab_limit, steps);
    if report.steps > 0 {
        model.save(model_path)?;
    }
    Ok(report)
}
