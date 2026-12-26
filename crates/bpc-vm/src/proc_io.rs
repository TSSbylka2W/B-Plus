use crate::error::VmError;
use crate::exec::Vm;
use crate::stdlib::arg;
use bpc_hir::BuiltinFunction;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const CAPTURE_CAP: usize = 1024 * 1024;
const DEFAULT_TIMEOUT_MS: i64 = 30_000;
const MAX_TIMEOUT_MS: i64 = 600_000;
const READER_GRACE_MS: u64 = 500;

pub fn builtin(vm: &mut Vm<'_>, kind: BuiltinFunction, args: &[u64]) -> Result<u64, VmError> {
    if kind != BuiltinFunction::ProcExecCapture {
        return Err(VmError::new("non-process builtin reached process runtime"));
    }
    let program = vm.memory.c_string(arg(args, 1)?)?;
    let extra = vm.memory.c_string(arg(args, 2)?)?;
    let timeout_ms = timeout_ms(arg(args, 3)?.cast_signed());
    let program = String::from_utf8_lossy(&program).into_owned();
    let extra = String::from_utf8_lossy(&extra).into_owned();
    let mut envelope = Vec::new();
    match run_process(&program, &extra, timeout_ms) {
        Ok((code, timed_out, output)) => {
            let prefix = format!("{}\n{}\n", code, u8::from(timed_out));
            envelope.extend_from_slice(prefix.as_bytes());
            let text = String::from_utf8_lossy(&output);
            envelope.extend_from_slice(text.as_bytes());
        }
        Err(error) => {
            let prefix = format!("-1\n0\nfailed to spawn process: {error}");
            envelope.extend_from_slice(prefix.as_bytes());
        }
    }
    alloc_string(vm, &envelope)
}

fn timeout_ms(requested: i64) -> i64 {
    if requested <= 0 {
        DEFAULT_TIMEOUT_MS
    } else {
        requested.min(MAX_TIMEOUT_MS)
    }
}

fn build_command(program: &str, extra: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new(program);
        if !extra.is_empty() {
            command.raw_arg(extra);
        }
        command.creation_flags(0x0800_0000);
        command
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new("/bin/sh");
        command.arg("-c");
        if extra.is_empty() {
            command.arg(program);
        } else {
            command.arg(format!("{program} {extra}"));
        }
        command
    }
}

fn run_process(
    program: &str,
    extra: &str,
    timeout_ms: i64,
) -> Result<(i64, bool, Vec<u8>), std::io::Error> {
    let mut child = build_command(program, extra)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut readers = vec![];
    let buffer = Arc::new(Mutex::new(Vec::new()));
    let total = Arc::new(AtomicUsize::new(0));
    if let Some(stdout) = child.stdout.take() {
        readers.push(spawn_reader(stdout, buffer.clone(), total.clone()));
    }
    if let Some(stderr) = child.stderr.take() {
        readers.push(spawn_reader(stderr, buffer.clone(), total.clone()));
    }
    let started = Instant::now();
    let limit = Duration::from_millis(u64::try_from(timeout_ms).unwrap_or(30_000));
    let mut timed_out = false;
    let mut status_code = -1_i64;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                status_code = i64::from(status.code().unwrap_or(-1));
                break;
            }
            Ok(None) => {}
            Err(error) => {
                let _ = terminate(&mut child);
                let _ = error;
                break;
            }
        }
        if started.elapsed() >= limit {
            timed_out = true;
            status_code = -1;
            let _ = terminate(&mut child);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    join_readers(readers, Duration::from_millis(READER_GRACE_MS));
    let bytes = buffer.lock().map(|data| data.clone()).unwrap_or_default();
    Ok((status_code, timed_out, bytes))
}

fn spawn_reader<R: Read + Send + 'static>(
    mut source: R,
    buffer: Arc<Mutex<Vec<u8>>>,
    total: Arc<AtomicUsize>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut chunk = [0_u8; 8192];
        loop {
            let count = match source.read(&mut chunk) {
                Ok(0) => return,
                Ok(count) => count,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return,
            };
            let used = total.fetch_add(count, Ordering::Relaxed);
            let remaining = CAPTURE_CAP.saturating_sub(used);
            let take = count.min(remaining);
            if take > 0
                && let Ok(mut output) = buffer.lock()
            {
                output.extend_from_slice(&chunk[..take]);
            }
            if take < count || used.saturating_add(count) >= CAPTURE_CAP {
                return;
            }
        }
    })
}

#[cfg(windows)]
fn terminate(child: &mut Child) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    let _ = Command::new("taskkill")
        .args(["/F", "/T", "/PID", &child.id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000)
        .status();
    let _ = child.kill();
    let _ = child.wait();
    Ok(())
}

#[cfg(not(windows))]
fn terminate(child: &mut Child) -> std::io::Result<()> {
    let _ = Command::new("kill")
        .args(["-KILL", &child.id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
    Ok(())
}

fn join_readers(mut readers: Vec<JoinHandle<()>>, grace: Duration) {
    let deadline = Instant::now() + grace;
    loop {
        let mut pending = Vec::new();
        for handle in readers {
            if handle.is_finished() {
                let _ = handle.join();
            } else {
                pending.push(handle);
            }
        }
        if pending.is_empty() {
            return;
        }
        if Instant::now() >= deadline {
            return;
        }
        readers = pending;
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn alloc_string(vm: &mut Vm<'_>, bytes: &[u8]) -> Result<u64, VmError> {
    let address = vm.memory.alloc_bytes(bytes.len().saturating_add(1));
    vm.memory.write_bytes(address, bytes)?;
    let end = u64::try_from(bytes.len()).unwrap_or(0);
    vm.memory.write_bytes(address.saturating_add(end), &[0])?;
    Ok(address)
}
