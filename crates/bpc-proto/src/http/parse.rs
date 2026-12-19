use super::HttpVersion;
use super::headers::{Headers, validate_reason, validate_request_target, validate_token};
use crate::ProtoError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request<'a> {
    pub method: &'a str,
    pub target: &'a str,
    pub version: HttpVersion,
    pub headers: Headers<'a>,
    pub body: &'a [u8],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Response<'a> {
    pub version: HttpVersion,
    pub status: u16,
    pub reason: &'a str,
    pub headers: Headers<'a>,
    pub body: &'a [u8],
}

impl<'a> Request<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, ProtoError> {
        let end = find_header_end(data).ok_or(ProtoError::Incomplete)?;
        let head = text(&data[..end])?;
        let rest = data.get(end.saturating_add(4)..).unwrap_or(&[]);
        let (line, raw_headers) = match head.split_once("\r\n") {
            Some((line, headers)) => (line, headers),
            None => (head, ""),
        };
        let headers = Headers::parse(raw_headers)?;
        let mut parts = line.split(' ');
        let method = parts.next().ok_or(ProtoError::Invalid("missing method"))?;
        let target = parts.next().ok_or(ProtoError::Invalid("missing target"))?;
        let version_text = parts.next().ok_or(ProtoError::Invalid("missing version"))?;
        if parts.next().is_some() {
            return Err(ProtoError::Invalid("unexpected request-line field"));
        }
        validate_token(method)?;
        validate_request_target(target)?;
        let version = HttpVersion::parse(version_text)?;
        let body = match content_length(&headers)? {
            Some(length) => rest.get(..length).ok_or(ProtoError::Incomplete)?,
            None => &[],
        };
        Ok(Self {
            method,
            target,
            version,
            headers,
            body,
        })
    }
}

impl<'a> Response<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, ProtoError> {
        let end = find_header_end(data).ok_or(ProtoError::Incomplete)?;
        let head = text(&data[..end])?;
        let rest = data.get(end.saturating_add(4)..).unwrap_or(&[]);
        let (line, raw_headers) = match head.split_once("\r\n") {
            Some((line, headers)) => (line, headers),
            None => (head, ""),
        };
        let headers = Headers::parse(raw_headers)?;
        let mut parts = line.splitn(3, ' ');
        let version_text = parts.next().ok_or(ProtoError::Invalid("missing version"))?;
        let status_text = parts.next().ok_or(ProtoError::Invalid("missing status"))?;
        let reason = parts.next().unwrap_or("");
        let version = HttpVersion::parse(version_text)?;
        let status = parse_status(status_text)?;
        validate_reason(reason)?;
        let body = match content_length(&headers)? {
            Some(length) => rest.get(..length).ok_or(ProtoError::Incomplete)?,
            None => rest,
        };
        Ok(Self {
            version,
            status,
            reason,
            headers,
            body,
        })
    }
}

fn text(bytes: &[u8]) -> Result<&str, ProtoError> {
    std::str::from_utf8(bytes).map_err(|_| ProtoError::Invalid("non-utf8 header block"))
}

fn find_header_end(data: &[u8]) -> Option<usize> {
    data.windows(4).position(|window| window == b"\r\n\r\n")
}

fn parse_status(text: &str) -> Result<u16, ProtoError> {
    if text.len() != 3 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ProtoError::Invalid("invalid status code"));
    }
    text.parse::<u16>()
        .map_err(|_| ProtoError::Invalid("invalid status code"))
}

fn content_length(headers: &Headers<'_>) -> Result<Option<usize>, ProtoError> {
    if headers.get("Transfer-Encoding").is_some() {
        return Err(ProtoError::Unsupported("transfer-encoding"));
    }
    if headers.count_name("Content-Length") > 1 {
        return Err(ProtoError::Invalid("duplicate content-length"));
    }
    let Some(value) = headers.get("Content-Length") else {
        return Ok(None);
    };
    let length = value
        .parse::<usize>()
        .map_err(|_| ProtoError::Invalid("invalid content-length"))?;
    Ok(Some(length))
}
