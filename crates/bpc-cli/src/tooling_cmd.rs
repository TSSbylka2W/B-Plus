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
        Command::Modernize { path, write } => Some(modernize_file(path, *write)),
        _ => None,
    }
}

pub fn format_source(path: &str, write: bool) -> Result<(), CliError> {
    let formatted = pipeline::with_source(path, crate::formatter::format_source)?;
    if write {
        std::fs::write(path, formatted.as_bytes())
            .map_err(|error| CliError::io(format!("cannot write `{path}`: {error}")))?;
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
        std::fs::write(path, fixed.as_bytes())
            .map_err(|error| CliError::io(format!("cannot write `{path}`: {error}")))?;
    }
    Ok(())
}

pub fn explain_code(code: &str, json: bool) -> Result<(), CliError> {
    let entry = crate::explain::lookup(code).map_err(CliError::usage)?;
    let format = if json {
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

fn modernize_file(path: &str, write: bool) -> Result<u8, CliError> {
    let source = std::fs::read_to_string(path)
        .map_err(|error| CliError::io(format!("cannot read `{path}`: {error}")))?;
    let modern = crate::modernize::modernize_source(&source);
    if write {
        if modern != source {
            std::fs::write(path, modern.as_bytes())
                .map_err(|error| CliError::io(format!("cannot write `{path}`: {error}")))?;
        }
        write_stdout(format!("modernized {path}\n").as_bytes()).map(|()| 0)
    } else {
        write_stdout(modern.as_bytes()).map(|()| 0)
    }
}
