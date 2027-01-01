use crate::error::CliError;
use bpc_debug::{RunOutcome, compile_debug, render_view, run_session, serve_dap};
use std::io::{BufRead, BufReader, Write};

pub fn dispatch(args: &[String]) -> Option<Result<u8, CliError>> {
    match args.first()?.as_str() {
        "debug" => Some(run_debug(&args[1..])),
        "dap" => Some(run_dap(&args[1..])),
        "view" => Some(run_view(&args[1..])),
        _ => None,
    }
}

fn read_source(args: &[String], usage: &str) -> Result<(String, String), CliError> {
    let path = args
        .first()
        .ok_or_else(|| CliError::usage(usage.to_owned()))?;
    let source = std::fs::read_to_string(path)
        .map_err(|error| CliError::io(format!("cannot read `{path}`: {error}")))?;
    Ok((path.clone(), source))
}

fn run_debug(args: &[String]) -> Result<u8, CliError> {
    let (path, source) = read_source(args, "usage: bpc debug <file.bplus>")?;
    let program = compile_debug(&source, &path).map_err(CliError::Diagnostics)?;
    let reader: Box<dyn BufRead> = Box::new(BufReader::new(std::io::stdin()));
    let writer: Box<dyn Write> = Box::new(std::io::stdout());
    let outcome = run_session(program, reader, writer).map_err(CliError::Runtime)?;
    if let RunOutcome::Finished { stdout } = outcome {
        let _ = std::io::stdout().write_all(&stdout);
    }
    Ok(0)
}

fn run_dap(args: &[String]) -> Result<u8, CliError> {
    let (path, source) = read_source(args, "usage: bpc dap <file.bplus>")?;
    let program = compile_debug(&source, &path).map_err(CliError::Diagnostics)?;
    let reader: Box<dyn BufRead> = Box::new(BufReader::new(std::io::stdin()));
    let writer: Box<dyn Write> = Box::new(std::io::stdout());
    serve_dap(program, reader, writer).map_err(CliError::Runtime)?;
    Ok(0)
}

fn run_view(args: &[String]) -> Result<u8, CliError> {
    let (path, source) = read_source(args, "usage: bpc view <file.bplus> [-o out.html]")?;
    let output = match args.get(1).map(String::as_str) {
        Some("-o" | "--output") => args.get(2).cloned(),
        Some(_) => {
            return Err(CliError::usage(
                "usage: bpc view <file.bplus> [-o out.html]".to_owned(),
            ));
        }
        None => None,
    };
    let html = render_view(&source, &path).map_err(CliError::Diagnostics)?;
    match output {
        Some(target) => std::fs::write(&target, html)
            .map_err(|error| CliError::io(format!("cannot write `{target}`: {error}")))?,
        None => {
            let _ = std::io::stdout().write_all(html.as_bytes());
        }
    }
    Ok(0)
}
