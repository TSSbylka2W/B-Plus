use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

pub const DEFAULT_HOST: &str = "127.0.0.1";
pub const DEFAULT_PORT: u16 = 8787;
pub const DEFAULT_PROXY_PORT: u16 = 8788;
pub const DEFAULT_IDLE_SECONDS: u64 = 0;

pub fn default_root() -> PathBuf {
    let fixed = PathBuf::from("C:/B-Plus");
    if fixed.is_dir() {
        return fixed;
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn default_brain(root: &Path) -> PathBuf {
    let conversational = root.join(".bpc").join("neuro_7d_brain.bin");
    if conversational.exists() {
        return conversational;
    }
    root.join(".bpc").join("neuro_gpu_snn.bin")
}

pub fn connect(host: &str, port: u16, timeout: Duration) -> std::io::Result<TcpStream> {
    let address = format!("{host}:{port}")
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid socket address")
        })?;
    TcpStream::connect_timeout(&address, timeout)
}

pub fn health_ok(host: &str, port: u16) -> bool {
    let Ok(mut stream) = connect(host, port, Duration::from_millis(200)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    let request = format!(
        "GET /health HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut buffer = [0_u8; 256];
    let Ok(read) = stream.read(&mut buffer) else {
        return false;
    };
    let text = String::from_utf8_lossy(&buffer[..read]);
    text.starts_with("HTTP/1.1 200") || text.starts_with("HTTP/1.0 200")
}

fn executable() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("bpc.exe"))
}

#[cfg(windows)]
fn hide_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_window(_command: &mut Command) {}

fn spawn_hidden(command: &mut Command) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    hide_window(command);
    command.spawn().is_ok()
}

pub fn spawn_serve(
    host: &str,
    port: u16,
    root: &Path,
    brain: &Path,
    idle_timeout: u64,
) -> bool {
    let mut command = Command::new(executable());
    command
        .arg("neuro")
        .arg("serve")
        .arg("--host")
        .arg(host)
        .arg("--port")
        .arg(port.to_string())
        .arg("--idle-timeout")
        .arg(idle_timeout.to_string())
        .arg("--root")
        .arg(root)
        .arg("--brain")
        .arg(brain);
    spawn_hidden(&mut command)
}

pub fn ensure_serve_ready(
    host: &str,
    port: u16,
    root: &Path,
    brain: &Path,
    idle_timeout: u64,
) -> bool {
    if health_ok(host, port) {
        return true;
    }
    let _ = spawn_serve(host, port, root, brain, idle_timeout);
    for _ in 0..120 {
        thread::sleep(Duration::from_millis(100));
        if health_ok(host, port) {
            return true;
        }
    }
    false
}

fn spawn_proxy(
    listen_host: &str,
    listen_port: u16,
    host: &str,
    port: u16,
    root: &Path,
    brain: &Path,
    idle_timeout: u64,
) -> bool {
    let mut command = Command::new(executable());
    command
        .arg("neuro")
        .arg("proxy")
        .arg("--listen-host")
        .arg(listen_host)
        .arg("--listen-port")
        .arg(listen_port.to_string())
        .arg("--host")
        .arg(host)
        .arg("--port")
        .arg(port.to_string())
        .arg("--root")
        .arg(root)
        .arg("--brain")
        .arg(brain)
        .arg("--idle-timeout")
        .arg(idle_timeout.to_string());
    spawn_hidden(&mut command)
}

pub fn ensure_proxy_ready(
    listen_host: &str,
    listen_port: u16,
    host: &str,
    port: u16,
    root: &Path,
    brain: &Path,
    idle_timeout: u64,
) -> bool {
    if connect(listen_host, listen_port, Duration::from_millis(100)).is_ok() {
        return true;
    }
    let _ = spawn_proxy(
        listen_host,
        listen_port,
        host,
        port,
        root,
        brain,
        idle_timeout,
    );
    for _ in 0..60 {
        thread::sleep(Duration::from_millis(100));
        if connect(listen_host, listen_port, Duration::from_millis(100)).is_ok() {
            return true;
        }
    }
    false
}

pub fn ensure_serve_defaults() -> bool {
    let root = default_root();
    let brain = default_brain(&root);
    ensure_serve_ready(
        DEFAULT_HOST,
        DEFAULT_PORT,
        &root,
        &brain,
        DEFAULT_IDLE_SECONDS,
    )
}

pub fn wake_for_mcp() -> bool {
    let root = default_root();
    let brain = default_brain(&root);
    let proxy = ensure_proxy_ready(
        DEFAULT_HOST,
        DEFAULT_PROXY_PORT,
        DEFAULT_HOST,
        DEFAULT_PORT,
        &root,
        &brain,
        DEFAULT_IDLE_SECONDS,
    );
    let serve = ensure_serve_ready(
        DEFAULT_HOST,
        DEFAULT_PORT,
        &root,
        &brain,
        DEFAULT_IDLE_SECONDS,
    );
    proxy || serve
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn health_probe_reads_ok_response_and_refused_port_fails() {
        let Ok(listener) = TcpListener::bind("127.0.0.1:0") else {
            return;
        };
        let port = listener.local_addr().map_or(0, |addr| addr.port());
        let worker = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = [0_u8; 128];
                let _ = stream.read(&mut buffer);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            }
        });
        assert!(health_ok("127.0.0.1", port));
        let _ = worker.join();
        assert!(!health_ok("127.0.0.1", port));
    }
}
