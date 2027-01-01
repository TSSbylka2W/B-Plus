use crate::args::Command;
use crate::error::CliError;
use crate::native::write_stdout;
use crate::pipeline;
use bpc_vault::QueryOptions;
use std::path::Path;

pub fn dispatch_tooling(command: &Command) -> Option<Result<u8, CliError>> {
    match command {
        Command::Llms => Some(write_stdout(crate::llms::render().as_bytes()).map(|()| 0)),
        Command::Init { path } => Some(
            crate::init::run(path.as_deref())
                .map_err(CliError::io)
                .and_then(|text| write_stdout(text.as_bytes()).map(|()| 0)),
        ),
        Command::Mcp => Some(crate::mcp::serve().map_err(CliError::Runtime).map(|()| 0)),
        Command::VaultQuery {
            query,
            layers,
            budget,
        } => Some(vault_query(query, *layers, *budget)),
        Command::VaultIndex { root } => Some(vault_index(root.as_deref())),
        Command::VaultSync { root } => Some(vault_sync(root.as_deref())),
        Command::Modernize { path, write } => Some(modernize_file(path, *write)),
        _ => dispatch_neuro_tooling(command),
    }
}

fn dispatch_neuro_tooling(command: &Command) -> Option<Result<u8, CliError>> {
    match command {
        Command::NeuroTrain { steps } => Some(crate::neuro_train::train(*steps)),
        Command::NeuroSft { epochs, limit } => Some(crate::neuro_sft::run(*epochs, *limit)),
        Command::NeuroPretrain {
            corpus,
            max_bytes,
            steps,
            vocab,
        } => Some(crate::neuro_pretrain::run(
            corpus, *max_bytes, *steps, *vocab,
        )),
        Command::NeuroRead {
            path,
            limit,
            replay,
        } => Some(crate::neuro_read::run(path, *limit, *replay)),
        Command::NeuroAgent {
            std_only,
            limit,
            apply,
        } => Some(crate::neuro_agent::run(*std_only, *limit, *apply)),
        Command::NeuroPhase1 {
            docs,
            samples,
            neurons,
            batch,
        } => Some(crate::neuro_phase1::run(*docs, *samples, *neurons, *batch)),
        Command::NeuroCorpus { count } => Some(crate::neuro_corpus::run(*count)),
        Command::NeuroPhase2 {
            tasks,
            batch,
            iterations,
            clippy,
        } => Some(crate::neuro_phase2::run(
            *tasks,
            *batch,
            *iterations,
            *clippy,
        )),
        Command::NeuroDistill {
            epochs,
            limit,
            seed,
        } => Some(crate::neuro_distill::run(*epochs, *limit, *seed)),
        Command::NeuroLive {
            cycles,
            interval_ms,
            pause_poll_ms,
            auto_train,
            auto_rounds,
            auto_tasks,
            auto_batch,
            auto_iterations,
            auto_samples,
            auto_seed,
            say,
        } => Some(crate::neuro_live::run(&crate::neuro_live::LiveOptions {
            cycles: *cycles,
            interval_ms: *interval_ms,
            pause_poll_ms: *pause_poll_ms,
            auto_train: *auto_train,
            auto_rounds: *auto_rounds,
            auto_tasks: *auto_tasks,
            auto_batch: *auto_batch,
            auto_iterations: *auto_iterations,
            auto_samples: *auto_samples,
            auto_seed: *auto_seed,
            say: say.clone(),
        })),
        _ => dispatch_neuro_agents(command),
    }
}

fn dispatch_neuro_agents(command: &Command) -> Option<Result<u8, CliError>> {
    match command {
        Command::NeuroCodeAgent {
            language,
            target,
            signature,
            test,
            batch,
            iterations,
            cargo_check,
        } => Some(crate::neuro_code_agent::run(
            language,
            target,
            signature,
            test.as_deref(),
            *batch,
            *iterations,
            *cargo_check,
        )),
        Command::NeuroTaskAgent {
            task,
            batch,
            iterations,
            cargo_check,
        } => Some(crate::neuro_code_agent::run_task_file(
            task,
            *batch,
            *iterations,
            *cargo_check,
        )),
        Command::NeuroFix { path, write } => Some(crate::neuro_cmd::fix(path, *write)),
        Command::NeuroMigrate { root, iterations } => {
            Some(crate::neuro_migrate::run(root, *iterations))
        }
        Command::NeuroCalibrate { root } => {
            Some(crate::neuro_surgery::calibrate(root.as_deref()).map(|()| 0))
        }
        Command::NeuroOptTwist { cycles, target } => {
            Some(crate::neuro_opt_twist::run(*cycles, target))
        }
        Command::NeuroDuelDaemon { iterations, target } => {
            Some(crate::neuro_opt_twist::run_duel_daemon(*iterations, target))
        }
        Command::NeuroAsk {
            query,
            brain,
            root,
            max_new,
        } => Some(
            crate::neuro_surgery::ask(query, brain.as_deref(), root.as_deref(), *max_new)
                .map(|()| 0),
        ),
        Command::NeuroServe { .. } | Command::NeuroProxy { .. } => dispatch_neuro_server(command),
        _ => None,
    }
}

fn dispatch_neuro_server(command: &Command) -> Option<Result<u8, CliError>> {
    match command {
        Command::NeuroServe {
            host,
            port,
            brain,
            root,
            max_new,
            idle_timeout,
        } => Some(
            crate::neuro_serve::serve(
                host,
                *port,
                brain.as_deref(),
                root.as_deref(),
                *max_new,
                *idle_timeout,
            )
            .map(|()| 0),
        ),
        Command::NeuroProxy {
            listen_host,
            listen_port,
            host,
            port,
            brain,
            root,
            idle_timeout,
        } => Some(
            crate::neuro_proxy::run(
                listen_host,
                *listen_port,
                host,
                *port,
                brain.as_deref(),
                root.as_deref(),
                *idle_timeout,
            )
            .map(|()| 0),
        ),
        _ => None,
    }
}

pub fn guard_write_file(path: &str, content: &str) -> Result<(), CliError> {
    let current = std::env::current_dir().unwrap_or_default();
    let root = bpc_vault::workspace_root(&current).unwrap_or_else(|| current.clone());
    let raw = Path::new(path);
    let target = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        current.join(raw)
    };
    bpc_neuro::safety_guard::guard_write(&root, &target, content).map_err(CliError::io)
}

pub fn format_source(path: &str, write: bool) -> Result<(), CliError> {
    let formatted = pipeline::with_source(path, crate::formatter::format_source)?;
    if write {
        guard_write_file(path, &formatted)?;
        Ok(())
    } else {
        write_stdout(formatted.as_bytes())
    }
}

pub fn fix_source_file(path: &str, write: bool) -> Result<(), CliError> {
    let (original, fixed) = crate::fixer::fix_file(path)?;
    if !write {
        return write_stdout(fixed.as_bytes());
    }
    if fixed != original {
        guard_write_file(path, &fixed)?;
    }
    Ok(())
}

pub fn explain_code(code: &str, json: bool, agent: bool) -> Result<(), CliError> {
    let entry = crate::explain::lookup(code).map_err(CliError::usage)?;
    let format = if agent {
        crate::explain::Format::Agent
    } else if json {
        crate::explain::Format::Json
    } else {
        crate::explain::Format::Human
    };
    write_stdout(crate::explain::render(entry, format).as_bytes())
}

fn current_root(root: Option<&str>) -> Result<std::path::PathBuf, CliError> {
    root.map_or_else(
        || {
            std::env::current_dir().map_err(|error| {
                CliError::io(format!("cannot determine current directory: {error}"))
            })
        },
        |path| Ok(Path::new(path).to_path_buf()),
    )
}

fn vault_query(query: &str, layers: u8, budget: usize) -> Result<u8, CliError> {
    let root = current_root(None)?;
    let vault = bpc_vault::load_index(&root).unwrap_or_else(|_| bpc_vault::build_vault(&root));
    let slice = bpc_vault::query(&vault, query, QueryOptions { layers, budget });
    write_stdout(slice.text.as_bytes()).map(|()| 0)
}

fn vault_index(root: Option<&str>) -> Result<u8, CliError> {
    let root = current_root(root)?;
    let (path, count) = bpc_vault::index_workspace(&root).map_err(CliError::io)?;
    let message = format!("indexed {count} nodes\nwrote {}\n", path.display());
    write_stdout(message.as_bytes()).map(|()| 0)
}

fn vault_sync(root: Option<&str>) -> Result<u8, CliError> {
    let root = current_root(root)?;
    let (path, count) = bpc_vault::sync_tree(&root).map_err(CliError::io)?;
    let message = format!("synced {count} nodes\nwrote {}\n", path.display());
    write_stdout(message.as_bytes()).map(|()| 0)
}

pub fn auto_sync_workspace() {
    let Ok(current) = std::env::current_dir() else {
        return;
    };
    let Some(root) = bpc_vault::workspace_root(&current) else {
        return;
    };
    let _ = bpc_vault::sync_if_stale(&root);
}

fn modernize_file(path: &str, write: bool) -> Result<u8, CliError> {
    let source = std::fs::read_to_string(path)
        .map_err(|error| CliError::io(format!("cannot read `{path}`: {error}")))?;
    let modern = crate::modernize::modernize_source(&source);
    if write {
        if modern != source {
            guard_write_file(path, &modern)?;
        }
        write_stdout(format!("modernized {path}\n").as_bytes()).map(|()| 0)
    } else {
        write_stdout(modern.as_bytes()).map(|()| 0)
    }
}
