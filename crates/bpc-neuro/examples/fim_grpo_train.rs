use bpc_neuro::brain_distill::{DistillConfig, encode_example, train_teacher_forced};
use bpc_neuro::brain_model::BrainModel;
use bpc_neuro::code_tokenizer::CodeTokenizer;
use bpc_neuro::fim_data::{DEFAULT_PAIR_LIMIT, collect_fim_pairs};
use std::path::Path;
use std::time::Instant;

fn epochs_from_env() -> usize {
    std::env::var("BPC_FIM_EPOCHS")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(2)
        .clamp(1, 6)
}

fn limit_from_env() -> usize {
    std::env::var("BPC_FIM_PAIRS")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(DEFAULT_PAIR_LIMIT)
        .clamp(10, 2000)
}

fn main() -> Result<(), String> {
    let tokenizer = CodeTokenizer::seeded();
    let limit = limit_from_env();
    let build_started = Instant::now();
    let pairs = collect_fim_pairs(limit);
    let fim_total = pairs.iter().filter(|pair| pair.kind == "fim").count();
    let error_fix_count = pairs.len().saturating_sub(fim_total);
    let mut examples = Vec::with_capacity(pairs.len());
    for pair in &pairs {
        if let Some(example) = encode_example(&tokenizer, &pair.prompt, &pair.response) {
            examples.push(example);
        }
    }
    let prompt_tokens: usize = examples.iter().map(|example| example.prompt.len()).sum();
    let response_tokens: usize = examples.iter().map(|example| example.response.len()).sum();
    println!(
        "fim_dataset pairs={} encoded={} fim={} error_fix={} prompt_tokens={} response_tokens={} build_ms={}",
        pairs.len(),
        examples.len(),
        fim_total,
        error_fix_count,
        prompt_tokens,
        response_tokens,
        build_started.elapsed().as_millis()
    );
    if examples.is_empty() {
        return Err("no fim training examples constructed".to_owned());
    }
    if std::env::var("BPC_FIM_DRY").ok().as_deref() == Some("1") {
        return Ok(());
    }
    let root = Path::new("C:/B-Plus");
    let mut brain = BrainModel::load_for_root(root).map_err(|error| error.to_string())?;
    println!(
        "brain neurons={} layers={} weights={}",
        brain.shape.neurons,
        brain.shape.layers,
        brain.weights.len()
    );
    let config = DistillConfig {
        epochs: epochs_from_env(),
        ..DistillConfig::default()
    };
    let train_started = Instant::now();
    let report = train_teacher_forced(&mut brain, &tokenizer, &examples, &config);
    println!(
        "fim_train examples={} epochs={} targets={} correct_before={} correct_after={} accuracy_before_milli={} accuracy_after_milli={} loss_before_milli={} loss_after_milli={} updates={} ops={} backend={} elapsed_ms={}",
        report.examples,
        report.epochs,
        report.targets,
        report.correct_before,
        report.correct_after,
        report.accuracy_before_milli,
        report.accuracy_after_milli,
        report.loss_before_milli,
        report.loss_after_milli,
        report.updates,
        report.ops,
        report.backend,
        train_started.elapsed().as_millis()
    );
    brain
        .save_for_root(root)
        .map_err(|error| error.to_string())?;
    println!("saved=weights_file_written");
    Ok(())
}
