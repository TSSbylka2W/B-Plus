use crate::error::CliError;
use crate::neuro_http::{Request, read_request, respond_json};
use crate::neuro_wake;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

struct Config {
    listen_host: String,
    listen_port: u16,
    host: String,
    port: u16,
    root: PathBuf,
    brain: PathBuf,
    idle_timeout: u64,
}

fn connect_upstream(config: &Config) -> Option<TcpStream> {
    if let Ok(stream) = neuro_wake::connect(&config.host, config.port, Duration::from_millis(300)) {
        return Some(stream);
    }
    if neuro_wake::ensure_serve_ready(
        &config.host,
        config.port,
        &config.root,
        &config.brain,
        config.idle_timeout,
    ) {
        return neuro_wake::connect(&config.host, config.port, Duration::from_millis(500)).ok();
    }
    None
}

fn forward(client: &mut TcpStream, request: &Request, config: &Config) -> io::Result<()> {
    let Some(mut upstream) = connect_upstream(config) else {
        return respond_json(
            client,
            503,
            "{\"error\":\"neuro serve unavailable after auto-wake\"}",
        );
    };
    let head = format!(
        "{} {} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        request.method,
        request.path,
        config.host,
        config.port,
        request.body.len()
    );
    let _ = upstream.set_read_timeout(Some(Duration::from_secs(300)));
    upstream.write_all(head.as_bytes())?;
    upstream.write_all(&request.body)?;
    upstream.flush()?;
    let mut buffer = [0_u8; 8192];
    loop {
        let read = upstream.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        client.write_all(&buffer[..read])?;
        client.flush()?;
    }
    Ok(())
}

fn handle_connection(mut client: TcpStream, config: &Config) {
    let Ok(Some(request)) = read_request(&mut client) else {
        return;
    };
    if let Err(error) = forward(&mut client, &request, config) {
        eprintln!(
            "neuro proxy error {} {}: {error}",
            request.method, request.path
        );
        let _ = respond_json(
            &mut client,
            502,
            "{\"error\":\"neuro proxy upstream error\"}",
        );
    }
}

fn resolve_paths(root: Option<&str>, brain: Option<&str>) -> (PathBuf, PathBuf) {
    let root_path = root.map_or_else(neuro_wake::default_root, PathBuf::from);
    let brain_path = brain.map_or_else(|| neuro_wake::default_brain(&root_path), PathBuf::from);
    (root_path, brain_path)
}

pub fn run(
    listen_host: &str,
    listen_port: u16,
    host: &str,
    port: u16,
    brain: Option<&str>,
    root: Option<&str>,
    idle_timeout: u64,
) -> Result<(), CliError> {
    let (root_path, brain_path) = resolve_paths(root, brain);
    let config = Arc::new(Config {
        listen_host: listen_host.to_owned(),
        listen_port,
        host: host.to_owned(),
        port,
        root: root_path,
        brain: brain_path,
        idle_timeout,
    });
    let address = format!("{}:{}", config.listen_host, config.listen_port);
    let listener = TcpListener::bind(&address)
        .map_err(|error| CliError::io(format!("cannot bind proxy `{address}`: {error}")))?;
    eprintln!(
        "neuro proxy listening http://{address} -> http://{}:{} root={} brain={} idle_timeout={}",
        config.host,
        config.port,
        config.root.display(),
        config.brain.display(),
        config.idle_timeout
    );
    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let shared = Arc::clone(&config);
                thread::spawn(move || handle_connection(stream, &shared));
            }
            Err(error) => eprintln!("neuro proxy accept error: {error}"),
        }
    }
    Ok(())
}
