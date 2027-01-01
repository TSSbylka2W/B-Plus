use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const MAX_HEADER_BYTES: usize = 1_048_576;
const MAX_BODY_BYTES: usize = 33_554_432;
const HEADER_TIMEOUT_SECONDS: u64 = 30;

pub struct Request {
    pub method: String,
    pub path: String,
    pub body: Vec<u8>,
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn decode_chunked(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut position = 0_usize;
    loop {
        let line_end = find_bytes(bytes.get(position..)?, b"\r\n")? + position;
        let line = std::str::from_utf8(bytes.get(position..line_end)?).ok()?;
        let size_text = line.split(';').next()?.trim();
        let size = usize::from_str_radix(size_text, 16).ok()?;
        position = line_end.checked_add(2)?;
        if size == 0 {
            return Some(out);
        }
        let chunk_end = position.checked_add(size)?;
        let chunk = bytes.get(position..chunk_end)?;
        out.extend_from_slice(chunk);
        if out.len() > MAX_BODY_BYTES {
            return None;
        }
        if bytes.get(chunk_end..chunk_end.checked_add(2)?)? != b"\r\n" {
            return None;
        }
        position = chunk_end.checked_add(2)?;
    }
}

fn header_value<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.split("\r\n").skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        if key.trim().eq_ignore_ascii_case(name) {
            Some(value.trim())
        } else {
            None
        }
    })
}

fn read_more(stream: &mut TcpStream, buffer: &mut Vec<u8>) -> io::Result<bool> {
    let mut chunk = [0_u8; 8192];
    let read = stream.read(&mut chunk)?;
    if read == 0 {
        return Ok(false);
    }
    buffer.extend_from_slice(&chunk[..read]);
    Ok(true)
}

pub fn read_request(stream: &mut TcpStream) -> io::Result<Option<Request>> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(HEADER_TIMEOUT_SECONDS)));
    let mut buffer = Vec::new();
    let header_end = loop {
        if let Some(position) = find_bytes(&buffer, b"\r\n\r\n") {
            break position;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "request headers too large",
            ));
        }
        if !read_more(stream, &mut buffer)? {
            if buffer.is_empty() {
                return Ok(None);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "incomplete request headers",
            ));
        }
    };
    let header_text = std::str::from_utf8(buffer.get(..header_end).unwrap_or_default())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "headers are not utf8"))?;
    let request_line = header_text.split("\r\n").next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let raw_path = parts.next().unwrap_or_default();
    let path = raw_path.split('?').next().unwrap_or_default().to_owned();
    let chunked = header_value(header_text, "transfer-encoding")
        .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"));
    let content_length = match header_value(header_text, "content-length") {
        Some(value) => value
            .parse::<usize>()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid content length"))?,
        None => 0,
    };
    if content_length > MAX_BODY_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "request body too large",
        ));
    }
    let body_start = header_end.saturating_add(4);
    let mut body = buffer.get(body_start..).unwrap_or_default().to_vec();
    if chunked {
        let decoded = loop {
            if let Some(decoded) = decode_chunked(&body) {
                break decoded;
            }
            if !read_more(stream, &mut body)? {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "incomplete chunked body",
                ));
            }
        };
        body = decoded;
    } else {
        while body.len() < content_length {
            if !read_more(stream, &mut body)? {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "incomplete request body",
                ));
            }
        }
        body.truncate(content_length);
    }
    Ok(Some(Request { method, path, body }))
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        500 => "Internal Server Error",
        _ => "Unknown",
    }
}

pub fn respond(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\n\r\n",
        reason(status),
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

pub fn respond_json(stream: &mut TcpStream, status: u16, body: &str) -> io::Result<()> {
    respond(
        stream,
        status,
        "application/json; charset=utf-8",
        body.as_bytes(),
    )
}

pub fn start_sse(stream: &mut TcpStream) -> io::Result<()> {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\n\r\n";
    stream.write_all(head.as_bytes())?;
    stream.flush()
}

pub fn sse_event(stream: &mut TcpStream, data: &str) -> io::Result<()> {
    stream.write_all(b"data: ")?;
    stream.write_all(data.as_bytes())?;
    stream.write_all(b"\n\n")?;
    stream.flush()
}
