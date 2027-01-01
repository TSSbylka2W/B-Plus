mod json_id;

use crate::json_id::{escape_json, extract_id};
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime};

const SPAWN_ATTEMPTS: usize = 40;
const SEND_ATTEMPTS: usize = 2;

struct Backend {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
    modified: Option<SystemTime>,
}

fn backend_command() -> Vec<String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if !args.is_empty() {
        return args;
    }
    let name = if cfg!(windows) { "bpc.exe" } else { "bpc" };
    let root = env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    vec![
        root.join(name).to_string_lossy().into_owned(),
        "mcp".to_owned(),
    ]
}

fn backend_changed(command: &[String], backend: &Backend) -> bool {
    let Some(program) = command.first() else {
        return false;
    };
    let Ok(modified) = fs::metadata(program).and_then(|meta| meta.modified()) else {
        return false;
    };
    backend.modified != Some(modified)
}

fn spawn_backend(command: &[String]) -> Result<Backend, String> {
    let (program, args) = command
        .split_first()
        .ok_or_else(|| "missing MCP backend command".to_owned())?;
    let modified = fs::metadata(program).and_then(|meta| meta.modified()).ok();
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| format!("cannot spawn `{program}`: {error}"))?;
    let Some(stdin) = child.stdin.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("MCP backend has no stdin".to_owned());
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("MCP backend has no stdout".to_owned());
    };
    Ok(Backend {
        child,
        stdin,
        stdout: BufReader::new(stdout),
        modified,
    })
}

fn spawn_with_retry(command: &[String]) -> Result<Backend, String> {
    let mut last_error = String::new();
    for attempt in 0..SPAWN_ATTEMPTS {
        match spawn_backend(command) {
            Ok(backend) => return Ok(backend),
            Err(error) => last_error = error,
        }
        if attempt + 1 < SPAWN_ATTEMPTS {
            thread::sleep(Duration::from_millis(100));
        }
    }
    Err(last_error)
}

fn stop_backend(backend: &mut Option<Backend>) {
    if let Some(mut running) = backend.take() {
        drop(running.stdin);
        let _ = running.child.kill();
        let _ = running.child.wait();
    }
}

fn dispatch(
    backend: &mut Option<Backend>,
    line: &str,
    expects_response: bool,
    output: &mut impl Write,
) -> Result<(), String> {
    let Some(running) = backend.as_mut() else {
        return Err("MCP backend is not running".to_owned());
    };
    running
        .stdin
        .write_all(line.as_bytes())
        .and_then(|()| running.stdin.write_all(b"\n"))
        .and_then(|()| running.stdin.flush())
        .map_err(|error| format!("cannot write to MCP backend: {error}"))?;
    if !expects_response {
        return Ok(());
    }
    let mut response = String::new();
    let count = running
        .stdout
        .read_line(&mut response)
        .map_err(|error| format!("cannot read MCP backend output: {error}"))?;
    if count == 0 {
        return Err("MCP backend closed stdout".to_owned());
    }
    output
        .write_all(response.as_bytes())
        .map_err(|error| format!("cannot write MCP output: {error}"))?;
    if !response.ends_with('\n') {
        output
            .write_all(b"\n")
            .map_err(|error| format!("cannot write MCP output: {error}"))?;
    }
    output
        .flush()
        .map_err(|error| format!("cannot flush MCP output: {error}"))
}

fn write_error(output: &mut impl Write, line: &str, message: &str) -> Result<(), String> {
    let id = extract_id(line).unwrap_or_else(|| "null".to_owned());
    let escaped = escape_json(message);
    writeln!(
        output,
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":-32000,\"message\":\"{escaped}\"}}}}"
    )
    .map_err(|error| format!("cannot write MCP error: {error}"))?;
    output
        .flush()
        .map_err(|error| format!("cannot flush MCP error: {error}"))
}

fn handle_line(
    command: &[String],
    backend: &mut Option<Backend>,
    line: &str,
    output: &mut impl Write,
) -> Result<(), String> {
    if backend
        .as_ref()
        .is_some_and(|running| backend_changed(command, running))
    {
        stop_backend(backend);
    }
    let expects_response = extract_id(line).is_some();
    let mut last_error = String::new();
    for _ in 0..SEND_ATTEMPTS {
        if backend.is_none() {
            match spawn_with_retry(command) {
                Ok(running) => *backend = Some(running),
                Err(error) => {
                    last_error = error;
                    break;
                }
            }
        }
        match dispatch(backend, line, expects_response, output) {
            Ok(()) => return Ok(()),
            Err(error) => {
                last_error = error;
                stop_backend(backend);
            }
        }
    }
    if expects_response {
        write_error(output, line, &last_error)
    } else {
        Ok(())
    }
}

fn main() {
    let command = backend_command();
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    let mut backend: Option<Backend> = None;
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(value) => value,
            Err(error) => {
                eprintln!("cannot read MCP input: {error}");
                break;
            }
        };
        let clean = line.strip_prefix('\u{feff}').unwrap_or(&line);
        if clean.trim().is_empty() {
            continue;
        }
        if let Err(error) = handle_line(&command, &mut backend, clean, &mut output) {
            eprintln!("MCP host error: {error}");
        }
    }
    stop_backend(&mut backend);
}
