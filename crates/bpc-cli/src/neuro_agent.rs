use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::{load_assets, load_or_new_core, save_core_and_vocab, workspace_root};
use bpc_neuro::decoder::TransitionMask;
use bpc_neuro::dispatch::{backend_label, plan};
use bpc_neuro::snn_core::SnnCore;
use bpc_neuro::stdp::StdpTrainer;
use bpc_neuro::tokenizer::Tokenizer;
use bpc_neuro::trainer::context_state;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_CONTEXT_TOKENS: usize = 24;
const GPU_BATCH_THRESHOLD: usize = 32;

struct Agent {
    root: PathBuf,
    sandbox: PathBuf,
    tokenizer: Tokenizer,
    mask: TransitionMask,
    core: SnnCore,
    trainer: StdpTrainer,
    processed: usize,
    verified: usize,
    applied: usize,
}

struct Attempt {
    label: &'static str,
    candidate: String,
}

fn collect_bplus(root: &Path, directory: &Path, limit: usize, out: &mut Vec<String>) {
    if out.len() >= limit {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        if out.len() >= limit {
            return;
        }
        if path.is_dir() {
            collect_bplus(root, &path, limit, out);
            continue;
        }
        if path.extension().and_then(|value| value.to_str()) != Some("bplus") {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push(relative);
    }
}

fn build_attempts(source: &str, relative: &str) -> Vec<Attempt> {
    let (fixed, _) = crate::fixer::fix_source(source, relative);
    let modern = crate::modernize::modernize_source(source);
    let chained = crate::modernize::modernize_source(&fixed);
    let raw = [
        ("fixer", fixed),
        ("modernize", modern),
        ("fixer+modernize", chained),
    ];
    let mut attempts = Vec::new();
    for (label, candidate) in raw {
        if candidate == source
            || attempts
                .iter()
                .any(|item: &Attempt| item.candidate == candidate)
        {
            continue;
        }
        attempts.push(Attempt { label, candidate });
    }
    attempts
}

impl Agent {
    fn new(root: PathBuf) -> Self {
        let (tokenizer, mask) = load_assets(&root);
        let core = load_or_new_core(&root);
        let sandbox = root.join(".bpc").join("neuro_sandbox");
        Self {
            root,
            sandbox,
            tokenizer,
            mask,
            core,
            trainer: StdpTrainer::new(),
            processed: 0,
            verified: 0,
            applied: 0,
        }
    }

    fn write_sandbox(&self, relative: &str, content: &str) -> Result<String, CliError> {
        let path = self.sandbox.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| CliError::io(format!("cannot create sandbox: {error}")))?;
        }
        fs::write(&path, content.as_bytes())
            .map_err(|error| CliError::io(format!("cannot write sandbox file: {error}")))?;
        Ok(path.to_string_lossy().into_owned())
    }

    fn compiler_reward(&mut self, candidate: &str, ok: bool, code: Option<&str>) -> i16 {
        let mut ids = self.tokenizer.encode(candidate);
        ids.truncate(MAX_CONTEXT_TOKENS);
        let state = context_state(&self.tokenizer, &ids);
        let output = self.core.forward(&state);
        self.trainer
            .apply_compiler_feedback(&mut self.core, &output.trace, ok, code)
    }

    fn process(&mut self, relative: &str, source: &str, apply: bool) -> Result<String, CliError> {
        let attempts = build_attempts(source, relative);
        if attempts.is_empty() {
            return Ok(format!("{relative}: unchanged"));
        }
        let mut last = format!("{relative}: no verified candidate");
        for attempt in attempts {
            let sandbox_path = self.write_sandbox(relative, &attempt.candidate)?;
            let check =
                crate::check_cache::check_source_with_root(&attempt.candidate, &sandbox_path, None);
            let mut ok = check.is_ok();
            let mut code = match &check {
                Ok(()) => None,
                Err(items) => items.first().map(|item| item.id().to_string()),
            };
            let has_tests = attempt.candidate.contains("test \"");
            let mut tests_label = "skipped";
            if ok && has_tests {
                let test_ok = crate::tester::run(&sandbox_path).is_ok();
                tests_label = if test_ok { "ok" } else { "failed" };
                ok = test_ok;
                if !test_ok {
                    code = None;
                }
            }
            let delta = self.compiler_reward(&attempt.candidate, ok, code.as_deref());
            if ok {
                self.verified += 1;
                let applied_note = if apply {
                    let target = self.root.join(relative);
                    fs::write(&target, attempt.candidate.as_bytes()).map_err(|error| {
                        CliError::io(format!("cannot write `{}`: {error}", target.display()))
                    })?;
                    self.applied += 1;
                    "yes"
                } else {
                    "no"
                };
                return Ok(format!(
                    "{relative}: candidate={} check=ok tests={tests_label} reward={delta} applied={applied_note}",
                    attempt.label
                ));
            }
            last = format!(
                "{relative}: candidate={} check=fail code={} tests={tests_label} reward={delta}",
                attempt.label,
                code.as_deref().unwrap_or("none")
            );
        }
        let _ = self.write_sandbox(relative, source)?;
        Ok(last)
    }
}

pub fn run(std_only: bool, limit: usize, apply: bool) -> Result<u8, CliError> {
    if !std_only {
        return Err(CliError::usage("`neuro agent` requires `--std`"));
    }
    let root = workspace_root()?;
    let mut agent = Agent::new(root);
    let mut files = Vec::new();
    collect_bplus(&agent.root, &agent.root.join("std"), limit, &mut files);
    let batch = if files.len() >= GPU_BATCH_THRESHOLD {
        files.len()
    } else {
        1
    };
    let plan_info = plan(batch);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "neuro agent --std: files={} limit={} apply={} dispatch={} synapses={} vault_rules={} forbidden={}",
        files.len(),
        limit,
        apply,
        backend_label(plan_info.backend),
        agent.core.synapse_count(),
        agent.mask.vault_rules,
        agent.mask.forbidden_pairs
    );
    for relative in &files {
        let path = agent.root.join(relative);
        let source = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                let _ = writeln!(out, "{relative}: read-error={error}");
                continue;
            }
        };
        agent.processed += 1;
        let line = agent.process(relative, &source, apply)?;
        let _ = writeln!(out, "{line}");
    }
    let gpu_report = crate::gpu_exec::run_synapse_batch(&agent.core, &agent.root);
    save_core_and_vocab(&agent.root, &agent.core, &agent.tokenizer)?;
    let _ = writeln!(out, "{}", gpu_report.format_line());
    let _ = writeln!(
        out,
        "summary: processed={} verified={} applied={} reward_sum={} sandbox={}",
        agent.processed,
        agent.verified,
        agent.applied,
        agent.trainer.stats.reward_sum,
        agent.sandbox.display()
    );
    write_stdout(out.as_bytes()).map(|()| 0)
}
