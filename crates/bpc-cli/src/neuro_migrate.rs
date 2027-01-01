use crate::error::CliError;
use crate::native::write_stdout;
use bpc_neuro::brain_model::BrainModel;
use bpc_neuro::code_tokenizer::CodeTokenizer;
use bpc_neuro::neuro_agent::{AgentTask, run_agent_task_on_brain};
use bpc_neuro::neuro_agent_opt::optimization_hits;
use bpc_neuro::phase1::shape_for_neurons;
use bpc_neuro::verify_pool::CodeLanguage;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

struct SourceFile {
    path: PathBuf,
    relative: String,
    source: String,
    lines: usize,
}

struct MigrateStats {
    files: usize,
    strict_before: usize,
    closed: usize,
    hard: usize,
    iterations: usize,
    stdp_updates: usize,
    formulas_found: usize,
    optimizations: usize,
    tokens_saved: usize,
}

fn strict_errors(source: &str, file: &str) -> Vec<String> {
    let outcome =
        crate::pipeline::frontend(source, file).and_then(|(program, resolution, checked)| {
            bpc_strict::check_strict(&program, &resolution, &checked, file)
                .map_err(|error| error.into_diagnostics())
        });
    match outcome {
        Ok(()) => Vec::new(),
        Err(items) => items
            .iter()
            .map(|item| format!("{}: {}", item.id(), item.message()))
            .collect(),
    }
}

fn collect_files(directory: &Path, root: &Path, out: &mut Vec<SourceFile>) -> Result<(), CliError> {
    let entries = fs::read_dir(directory)
        .map_err(|error| CliError::io(format!("cannot read {}: {error}", directory.display())))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if path.is_dir() {
            if name.starts_with('.') || name == "target" || name == "node_modules" {
                continue;
            }
            collect_files(&path, root, out)?;
        } else if path.extension().and_then(|value| value.to_str()) == Some("bplus") {
            let Ok(source) = fs::read_to_string(&path) else {
                continue;
            };
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let lines = source.lines().count();
            out.push(SourceFile {
                path,
                relative,
                source,
                lines,
            });
        }
    }
    Ok(())
}

fn task_signature(source: &str) -> String {
    let line = source
        .lines()
        .map(str::trim)
        .find(|line| line.contains("fn "))
        .unwrap_or("fn migrated_function() -> i64");
    let clean = line
        .split(['{', ';'])
        .next()
        .unwrap_or(line)
        .trim()
        .trim_end_matches("->")
        .trim();
    if clean.contains("fn ") {
        clean.to_owned()
    } else {
        "fn migrated_function() -> i64".to_owned()
    }
}

fn compact(text: &str, limit: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<&str>>().join(" ");
    collapsed.chars().take(limit).collect()
}

fn run_file(
    root: &Path,
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    file: &SourceFile,
    iterations: usize,
    stats: &mut MigrateStats,
    log: &mut String,
) -> Option<String> {
    let file_text = file.path.to_string_lossy().into_owned();
    let (fixed, fix_notes) = crate::fixer::fix_source(&file.source, &file_text);
    let fixed_errors = strict_errors(&fixed, &file_text);
    let mut task = AgentTask::new(CodeLanguage::BPlus, &file.relative, &task_signature(&fixed));
    task.task = Some("autonomous migration and mathematical optimization".to_owned());
    task.batch = 4;
    task.iterations = iterations.clamp(1, 8);
    task.optimize = true;
    task.seed_source = Some(fixed.clone());
    task.write_target = false;
    let outcome = run_agent_task_on_brain(root, &task, brain);
    let mut final_source = None;
    if let Ok(result) = outcome.as_ref() {
        stats.iterations = stats.iterations.saturating_add(result.iterations);
        stats.stdp_updates = stats.stdp_updates.saturating_add(result.stdp_updates);
        stats.formulas_found = stats
            .formulas_found
            .saturating_add(result.optimization_formulas.len());
        stats.optimizations = stats
            .optimizations
            .saturating_add(result.optimizations_applied.len());
        if result.success && strict_errors(&result.code, &file_text).is_empty() {
            final_source = Some(result.code.clone());
        }
    }
    if final_source.is_none() && fixed_errors.is_empty() {
        let (optimized, _) = bpc_neuro::neuro_agent_opt::optimize_source(&fixed);
        let candidate = if strict_errors(&optimized, &file_text).is_empty() {
            optimized
        } else {
            fixed.clone()
        };
        let hits = optimization_hits(&file.source, &candidate);
        stats.optimizations = stats.optimizations.saturating_add(hits.len());
        final_source = Some(candidate);
    }
    let Some(code) = final_source else {
        let outcome = outcome.map_err(|error| bpc_neuro::NeuroError::Model(error.to_string()));
        let diagnostics = outcome.as_ref().map_or_else(
            |error| error.to_string(),
            |result| result.diagnostics.clone(),
        );
        let errors = if fixed_errors.is_empty() {
            strict_errors(&fixed, &file_text)
        } else {
            fixed_errors
        };
        let detail = if errors.is_empty() {
            diagnostics
        } else {
            errors.join(" | ")
        };
        let _ = writeln!(
            log,
            "HARD {} fix_notes={} detail={}",
            file.relative,
            fix_notes.len(),
            compact(&detail, 240)
        );
        stats.hard = stats.hard.saturating_add(1);
        return Some(format!("{}\n{}\n", file.relative, detail));
    };
    if let Err(error) = bpc_neuro::safety_guard::guard_write(root, &file.path, &code) {
        stats.hard = stats.hard.saturating_add(1);
        let detail = format!("cannot write migrated source: {error}");
        let _ = writeln!(
            log,
            "HARD {} detail={}",
            file.relative,
            compact(&detail, 240)
        );
        return Some(format!("{}\n{}\n", file.relative, detail));
    }
    let tokens_before = tokenizer.encode(&file.source).len();
    let tokens_after = tokenizer.encode(&code).len();
    stats.tokens_saved = stats
        .tokens_saved
        .saturating_add(tokens_before.saturating_sub(tokens_after));
    let hits = outcome
        .as_ref()
        .map_or_default(|result| result.optimizations_applied.clone());
    let reward = outcome
        .as_ref()
        .map_or(1000, |result| result.best_reward_milli);
    let _ = writeln!(
        log,
        "OK {} reward={} optimizations={} tokens_saved={}",
        file.relative,
        reward,
        if hits.is_empty() {
            "none".to_owned()
        } else {
            hits.join(",")
        },
        tokens_before.saturating_sub(tokens_after)
    );
    stats.closed = stats.closed.saturating_add(1);
    None
}

pub fn run(root: &str, iterations: usize) -> Result<u8, CliError> {
    let started = Instant::now();
    let root_path = Path::new(root);
    if !root_path.is_dir() {
        return Err(CliError::usage(format!(
            "migration root directory not found: {}",
            root_path.display()
        )));
    }
    let mut files = Vec::new();
    collect_files(root_path, root_path, &mut files)?;
    files.sort_by(|left, right| {
        left.lines
            .cmp(&right.lines)
            .then_with(|| left.source.len().cmp(&right.source.len()))
            .then_with(|| left.relative.cmp(&right.relative))
    });
    let mut stats = MigrateStats {
        files: files.len(),
        strict_before: 0,
        closed: 0,
        hard: 0,
        iterations: 0,
        stdp_updates: 0,
        formulas_found: 0,
        optimizations: 0,
        tokens_saved: 0,
    };
    let mut hard_entries = String::new();
    for file in &files {
        if strict_errors(&file.source, &file.path.to_string_lossy()).is_empty() {
            stats.strict_before = stats.strict_before.saturating_add(1);
        }
    }
    let mut brain = if let Ok(model) = BrainModel::load_for_root(root_path) {
        model
    } else {
        let shape = shape_for_neurons(4096)
            .map_err(|error| CliError::Runtime(format!("brain shape error: {error}")))?;
        BrainModel::new(shape)
            .map_err(|error| CliError::Runtime(format!("brain init error: {error}")))?
    };
    let tokenizer = CodeTokenizer::seeded();
    let mut log = String::new();
    for file in &files {
        if let Some(entry) = run_file(
            root_path, &mut brain, &tokenizer, file, iterations, &mut stats, &mut log,
        ) {
            hard_entries.push_str(&entry);
        }
    }
    let brain_path = brain
        .save_for_root(root_path)
        .unwrap_or_else(|error| format!("save error: {error}"));
    let hard_path = root_path.join(".bpc").join("migrate_hard.txt");
    let _ = fs::create_dir_all(root_path.join(".bpc"));
    let _ = bpc_neuro::safety_guard::guard_write(root_path, &hard_path, &hard_entries);
    let percent = stats
        .closed
        .saturating_mul(100)
        .checked_div(stats.files)
        .unwrap_or(0);
    let mut report = String::new();
    let _ = writeln!(report, "{log}");
    let _ = writeln!(
        report,
        "neuro migrate report: root={} files={} strict_before={} closed={} ({percent}%) hard={} elapsed_ms={}",
        root_path.display(),
        stats.files,
        stats.strict_before,
        stats.closed,
        stats.hard,
        started.elapsed().as_millis()
    );
    let _ = writeln!(
        report,
        "gpu_iterations={} stdp_updates={} optimization_formulas_found={} optimizations_applied={} tokens_saved={}",
        stats.iterations,
        stats.stdp_updates,
        stats.formulas_found,
        stats.optimizations,
        stats.tokens_saved
    );
    let _ = writeln!(
        report,
        "brain={} hard_list={}",
        brain_path,
        hard_path.display()
    );
    write_stdout(report.as_bytes()).map(|()| u8::from(stats.hard > 0 && stats.closed == 0))
}
