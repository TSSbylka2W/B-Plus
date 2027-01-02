use bpc_neuro::brain_model::BrainModel;
use bpc_neuro::code_tokenizer::CodeTokenizer;
use bpc_neuro::online_distill::distill_tokens_batch_weighted_unmeasured;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Instant;
struct Config {
    corpus: PathBuf,
    root: PathBuf,
    batch_size: usize,
    steps: usize,
    epochs: usize,
    max_batches: usize,
    max_examples: usize,
    save_every: usize,
    trace_every: usize,
}
#[derive(Default)]
struct Totals {
    teacher_updates: usize,
    teacher_ops: usize,
    stdp_updates: usize,
    batches: usize,
    consumed: usize,
}
fn env_usize(name: &str, fallback: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(fallback)
}
fn env_path(name: &str, fallback: &str) -> PathBuf {
    std::env::var(name)
        .ok()
        .map(|value| PathBuf::from(value.trim()))
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from(fallback))
}
fn parse_config() -> Config {
    Config {
        corpus: env_path("BPC_SFT_CORPUS", "R:\\tmp\\sft_corpus.jsonl"),
        root: env_path("BPC_ROOT", "."),
        batch_size: env_usize("BPC_SFT_BATCH", 16).clamp(1, 64),
        steps: env_usize("BPC_SFT_STEPS", 3).clamp(1, 5),
        epochs: env_usize("BPC_SFT_EPOCHS", 1).clamp(1, 1000),
        max_batches: env_usize("BPC_SFT_MAX_BATCHES", 0),
        max_examples: env_usize("BPC_SFT_LIMIT", 0),
        save_every: env_usize("BPC_SFT_SAVE_EVERY", 200).max(1),
        trace_every: env_usize("BPC_SFT_TRACE_EVERY", 100).max(1),
    }
}
fn hex_digit(byte: u8) -> Option<u32> {
    match byte {
        b'0'..=b'9' => Some(u32::from(byte - b'0')),
        b'a'..=b'f' => Some(u32::from(byte - b'a') + 10),
        b'A'..=b'F' => Some(u32::from(byte - b'A') + 10),
        _ => None,
    }
}
fn hex4(bytes: &[u8], start: usize) -> Option<u32> {
    if start.saturating_add(4) > bytes.len() {
        return None;
    }
    let mut value = 0_u32;
    for offset in 0..4 {
        let digit = hex_digit(*bytes.get(start + offset)?)?;
        value = value.checked_mul(16)?.checked_add(digit)?;
    }
    Some(value)
}
fn push_escaped(bytes: &[u8], index: &mut usize, out: &mut String) -> bool {
    let Some(&kind) = bytes.get(*index) else {
        return false;
    };
    *index = index.saturating_add(1);
    match kind {
        b'n' => out.push('\n'),
        b'r' => out.push('\r'),
        b't' => out.push('\t'),
        b'"' => out.push('"'),
        b'\\' => out.push('\\'),
        b'/' => out.push('/'),
        b'u' => {
            let Some(code) = hex4(bytes, *index) else {
                return false;
            };
            *index = index.saturating_add(4);
            let Some(ch) = char::from_u32(code) else {
                return false;
            };
            out.push(ch);
        }
        _ => return false,
    }
    true
}
fn read_json_string(tail: &str) -> Option<String> {
    let bytes = tail.as_bytes();
    let mut out = String::new();
    let mut index = 0_usize;
    while index < bytes.len() {
        let byte = *bytes.get(index)?;
        if byte == b'"' {
            return Some(out);
        }
        if byte == b'\\' {
            index += 1;
            if !push_escaped(bytes, &mut index, &mut out) {
                return None;
            }
            continue;
        }
        let ch = tail.get(index..)?.chars().next()?;
        out.push(ch);
        index = index.saturating_add(ch.len_utf8());
    }
    None
}
fn field_string(line: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":\"");
    let start = line.find(&needle)?.saturating_add(needle.len());
    read_json_string(line.get(start..)?)
}
fn field_usize(line: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\":");
    let start = line.find(&needle)?.saturating_add(needle.len());
    let digits: String = line
        .get(start..)?
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse::<usize>().ok()
}
fn parse_corpus_line(line: &str) -> Option<(String, String, i32)> {
    let prompt = field_string(line, "prompt")?;
    let response = field_string(line, "response")?;
    let raw_weight = field_usize(line, "weight").unwrap_or(1).clamp(1, 8);
    let weight = i32::try_from(raw_weight).unwrap_or(1);
    if prompt.is_empty() || response.is_empty() {
        return None;
    }
    Some((prompt, response, weight))
}
fn load_lines(path: &Path) -> Result<Vec<String>, String> {
    let file = File::open(path).map_err(|error| format!("open {}: {error}", path.display()))?;
    let reader = BufReader::new(file);
    let mut lines = Vec::new();
    for line in reader.lines() {
        let line = line.map_err(|error| format!("read {}: {error}", path.display()))?;
        if !line.trim().is_empty() {
            lines.push(line);
        }
    }
    Ok(lines)
}
fn flush_batch(
    batch: &mut Vec<(Vec<u32>, String, i32)>,
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    steps: usize,
    totals: &mut Totals,
) -> bool {
    if batch.is_empty() {
        return false;
    }
    let report = distill_tokens_batch_weighted_unmeasured(batch, brain, tokenizer, steps);
    totals.teacher_updates = totals
        .teacher_updates
        .saturating_add(report.teacher_updates);
    totals.teacher_ops = totals.teacher_ops.saturating_add(report.teacher_ops);
    totals.stdp_updates = totals.stdp_updates.saturating_add(report.stdp_updates);
    batch.clear();
    true
}
fn log_batch(
    config: &Config,
    epoch: usize,
    totals: &Totals,
    started: Instant,
    batch_started: Instant,
) {
    if !totals.batches.is_multiple_of(config.trace_every) {
        return;
    }
    println!(
        "sft_batch epoch={} batches={} examples={} teacher_updates={} stdp_updates={} teacher_ops={} batch_ms={} elapsed_s={}",
        epoch,
        totals.batches,
        totals.consumed,
        totals.teacher_updates,
        totals.stdp_updates,
        totals.teacher_ops,
        batch_started.elapsed().as_millis(),
        started.elapsed().as_secs()
    );
}
fn save_if_needed(config: &Config, totals: &Totals, brain: &BrainModel) -> Result<(), String> {
    if !totals.batches.is_multiple_of(config.save_every) {
        return Ok(());
    }
    brain
        .save_for_root(&config.root)
        .map_err(|error| format!("save brain: {error}"))?;
    Ok(())
}
fn train(
    config: &Config,
    lines: &[String],
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
) -> Result<(usize, Totals, Instant), String> {
    let started = Instant::now();
    let mut totals = Totals::default();
    let mut batch: Vec<(Vec<u32>, String, i32)> = Vec::with_capacity(config.batch_size);
    let mut epoch = 0_usize;
    while epoch < config.epochs {
        let mut epoch_examples = 0_usize;
        for line in lines {
            if (config.max_examples > 0 && epoch_examples >= config.max_examples)
                || (config.max_batches > 0 && totals.batches >= config.max_batches)
            {
                break;
            }
            let Some((prompt, response, weight)) = parse_corpus_line(line) else {
                continue;
            };
            let tokens = tokenizer.encode(&prompt);
            if tokens.is_empty() {
                continue;
            }
            batch.push((tokens, response, weight));
            epoch_examples += 1;
            totals.consumed += 1;
            if batch.len() < config.batch_size {
                continue;
            }
            let batch_started = Instant::now();
            flush_batch(&mut batch, brain, tokenizer, config.steps, &mut totals);
            totals.batches += 1;
            log_batch(config, epoch, &totals, started, batch_started);
            save_if_needed(config, &totals, brain)?;
        }
        if flush_batch(&mut batch, brain, tokenizer, config.steps, &mut totals) {
            totals.batches += 1;
        }
        epoch += 1;
        if config.max_batches > 0 && totals.batches >= config.max_batches {
            break;
        }
    }
    Ok((epoch, totals, started))
}
fn run() -> Result<(), String> {
    let config = parse_config();
    let lines = load_lines(&config.corpus)?;
    if lines.is_empty() {
        return Err(format!("empty corpus {}", config.corpus.display()));
    }
    let tokenizer = CodeTokenizer::seeded();
    let mut brain =
        BrainModel::load_for_root(&config.root).map_err(|error| format!("load brain: {error}"))?;
    println!(
        "sft_start corpus={} lines={} batch={} steps={} epochs={} neurons={} layers={} vocab={}",
        config.corpus.display(),
        lines.len(),
        config.batch_size,
        config.steps,
        config.epochs,
        brain.shape.neurons,
        brain.shape.layers,
        tokenizer.len()
    );
    let (epochs_run, totals, started) = train(&config, &lines, &mut brain, &tokenizer)?;
    let saved = brain
        .save_for_root(&config.root)
        .map_err(|error| format!("save brain: {error}"))?;
    println!(
        "sft_done epochs={} batches={} examples={} teacher_updates={} teacher_ops={} stdp_updates={} elapsed_s={} saved={}",
        epochs_run,
        totals.batches,
        totals.consumed,
        totals.teacher_updates,
        totals.teacher_ops,
        totals.stdp_updates,
        started.elapsed().as_secs(),
        saved
    );
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("sft_corpus_train error: {error}");
        std::process::exit(1);
    }
}
