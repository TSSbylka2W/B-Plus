use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::{load_vault, save_core_and_vocab, workspace_root};
use bpc_neuro::corpus::{Corpus, load_workspace};
use bpc_neuro::decoder::TransitionMask;
use bpc_neuro::dispatch::{backend_label, plan};
use bpc_neuro::snn_core::SnnCore;
use bpc_neuro::stdp::StdpTrainer;
use bpc_neuro::tokenizer::Tokenizer;
use bpc_neuro::trainer::{context_state, token_step};
use std::fmt::Write as _;

const MAX_DOC_TOKENS: usize = 48;
const MIN_GPU_AGENT_STEPS: usize = 32;

struct BrokenSample {
    tokens: Vec<u32>,
    code: Option<String>,
}

fn encode_documents(tokenizer: &Tokenizer, corpus: &Corpus) -> Vec<Vec<u32>> {
    let mut encoded = Vec::new();
    for doc in &corpus.docs {
        if doc.broken {
            continue;
        }
        let mut ids = tokenizer.encode(&doc.source);
        ids.truncate(MAX_DOC_TOKENS);
        if ids.len() >= 2 {
            encoded.push(ids);
        }
    }
    encoded
}

fn load_broken_samples(tokenizer: &Tokenizer, corpus: &Corpus) -> Vec<BrokenSample> {
    let mut samples = Vec::new();
    for doc in corpus.broken_docs() {
        let code = match crate::check_cache::check_source_with_root(&doc.source, &doc.path, None) {
            Ok(()) => None,
            Err(diagnostics) => diagnostics.first().map(|item| item.id().to_string()),
        };
        let mut ids = tokenizer.encode(&doc.source);
        ids.truncate(MAX_DOC_TOKENS);
        if ids.len() >= 2 {
            samples.push(BrokenSample { tokens: ids, code });
        }
    }
    samples
}

fn compiler_penalty(
    core: &mut SnnCore,
    trainer: &mut StdpTrainer,
    tokenizer: &Tokenizer,
    broken: &[BrokenSample],
    step: usize,
) -> i16 {
    if broken.is_empty() {
        return 0;
    }
    let sample = &broken[step % broken.len()];
    let state = context_state(tokenizer, &sample.tokens);
    let output = core.forward(&state);
    trainer.apply_compiler_feedback(core, &output.trace, false, sample.code.as_deref())
}

fn run_steps(
    core: &mut SnnCore,
    trainer: &mut StdpTrainer,
    tokenizer: &Tokenizer,
    encoded: &[Vec<u32>],
    broken: &[BrokenSample],
    steps: usize,
    out: &mut String,
) -> u64 {
    let mut total_loss = 0_u64;
    if encoded.is_empty() {
        return total_loss;
    }
    for step in 0..steps {
        let doc = &encoded[step % encoded.len()];
        if doc.len() < 2 {
            continue;
        }
        let span = doc.len().saturating_sub(1);
        let position = 1 + (step.saturating_mul(7) % span);
        let Some(target) = doc.get(position).copied() else {
            continue;
        };
        let Some(context) = doc.get(..position) else {
            continue;
        };
        let report = token_step(core, trainer, tokenizer, context, target, step + 1);
        total_loss = total_loss.saturating_add(u64::from(report.loss));
        let penalty = compiler_penalty(core, trainer, tokenizer, broken, step);
        let _ = writeln!(
            out,
            "step={} loss={} reward={} derivative={} penalty={} target={} predicted={} updates={}",
            report.step,
            report.loss,
            report.reward,
            report.reward_derivative,
            penalty,
            report.target,
            report.predicted,
            report.updates
        );
    }
    total_loss
}

fn dispatch_label(steps: usize) -> String {
    let batch = if steps >= MIN_GPU_AGENT_STEPS {
        steps
    } else {
        1
    };
    let plan_info = plan(batch);
    format!(
        "{} lanes={}",
        backend_label(plan_info.backend),
        plan_info.lanes
    )
}

pub fn train(steps: usize) -> Result<u8, CliError> {
    let root = workspace_root()?;
    let corpus = load_workspace(&root)
        .map_err(|error| CliError::Runtime(format!("neuro corpus error: {error}")))?;
    let sources = corpus.valid_sources();
    let tokenizer = Tokenizer::train_from_sources(&sources);
    let vault = load_vault(&root);
    let mask = TransitionMask::from_vault(&vault, &tokenizer);
    let mut core = SnnCore::new();
    let mut trainer = StdpTrainer::new();
    let encoded = encode_documents(&tokenizer, &corpus);
    let broken = load_broken_samples(&tokenizer, &corpus);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "neuro train: docs={} trainable={} broken={} vocab={} synapses={} vault_rules={} forbidden={} dispatch={}",
        corpus.docs.len(),
        encoded.len(),
        broken.len(),
        tokenizer.len(),
        core.synapse_count(),
        mask.vault_rules,
        mask.forbidden_pairs,
        dispatch_label(steps)
    );
    let started = std::time::Instant::now();
    let total_loss = run_steps(
        &mut core,
        &mut trainer,
        &tokenizer,
        &encoded,
        &broken,
        steps,
        &mut out,
    );
    let gpu_report = crate::gpu_exec::run_synapse_batch(&core, &root);
    save_core_and_vocab(&root, &core, &tokenizer)?;
    let step_count = u64::try_from(steps).unwrap_or(u64::MAX).max(1);
    let average = total_loss / step_count;
    let _ = writeln!(
        out,
        "summary: steps={} avg_loss={} reward_sum={} updates={} reinforced={} suppressed={} elapsed_ms={}",
        steps,
        average,
        trainer.stats.reward_sum,
        trainer.stats.updates,
        trainer.stats.reinforced,
        trainer.stats.suppressed,
        started.elapsed().as_millis()
    );
    let _ = writeln!(out, "{}", gpu_report.format_line());
    let _ = writeln!(
        out,
        "saved {}/.bpc/neuro_vocab.bin {}/.bpc/neuro_snn10m.bin",
        root.display(),
        root.display()
    );
    write_stdout(out.as_bytes()).map(|()| 0)
}
