use super::HttpVersion;
use super::headers::{
    validate_header_value, validate_reason, validate_request_target, validate_token,
};
use crate::ProtoError;
use crate::checksum::ChecksumKind;

const MAX_HEADERS: usize = 16;

#[derive(Clone, Copy)]
struct HeaderStore<'a> {
    entries: [Option<(&'a str, &'a str)>; MAX_HEADERS],
    len: usize,
    overflow: bool,
}

impl<'a> HeaderStore<'a> {
    const fn new() -> Self {
        Self {
            entries: [None; MAX_HEADERS],
            len: 0,
            overflow: false,
        }
    }

    fn push(&mut self, name: &'a str, value: &'a str) {
        if let Some(slot) = self.entries.get_mut(self.len) {
            *slot = Some((name, value));
            self.len = self.len.saturating_add(1);
        } else {
            self.overflow = true;
        }
    }

    fn validate(&self) -> Result<(), ProtoError> {
        if self.overflow {
            return Err(ProtoError::HeaderLimit);
        }
        for (name, value) in self.iter() {
            validate_token(name)?;
            validate_header_value(value)?;
            if name.eq_ignore_ascii_case("content-length")
                || name.eq_ignore_ascii_case("transfer-encoding")
            {
                return Err(ProtoError::Invalid("reserved header"));
            }
        }
        Ok(())
    }

    fn iter(&self) -> impl Iterator<Item = (&'a str, &'a str)> + '_ {
        self.entries[..self.len].iter().filter_map(|entry| *entry)
    }
}

struct Writer<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl Writer<'_> {
    fn new(buf: &mut [u8]) -> Writer<'_> {
        Writer { buf, pos: 0 }
    }

    fn push(&mut self, bytes: &[u8]) -> Result<(), ProtoError> {
        let end = self
            .pos
            .checked_add(bytes.len())
            .ok_or(ProtoError::BufferTooSmall)?;
        let target = self
            .buf
            .get_mut(self.pos..end)
            .ok_or(ProtoError::BufferTooSmall)?;
        target.copy_from_slice(bytes);
        self.pos = end;
        Ok(())
    }

    fn push_byte(&mut self, byte: u8) -> Result<(), ProtoError> {
        self.push(&[byte])
    }

    fn push_usize(&mut self, mut value: usize) -> Result<(), ProtoError> {
        if value == 0 {
            return self.push_byte(b'0');
        }
        let mut digits = [0_u8; 20];
        let mut count = 0_usize;
        while value > 0 {
            let digit = u8::try_from(value % 10).unwrap_or(0);
            digits[count] = b'0'.saturating_add(digit);
            count = count.saturating_add(1);
            value /= 10;
        }
        for index in (0..count).rev() {
            self.push_byte(digits[index])?;
        }
        Ok(())
    }

    fn push_hex(&mut self, value: u64, digits: usize) -> Result<(), ProtoError> {
        for index in (0..digits).rev() {
            let shift = index.saturating_mul(4);
            let nibble = u8::try_from((value >> shift) & 0xF).unwrap_or(0);
            let byte = if nibble < 10 {
                b'0'.saturating_add(nibble)
            } else {
                b'a'.saturating_add(nibble.saturating_sub(10))
            };
            self.push_byte(byte)?;
        }
        Ok(())
    }
}

fn write_headers(
    writer: &mut Writer<'_>,
    headers: &HeaderStore<'_>,
    body: &[u8],
    checksum: Option<ChecksumKind>,
) -> Result<(), ProtoError> {
    headers.validate()?;
    for (name, value) in headers.iter() {
        writer.push(name.as_bytes())?;
        writer.push(b": ")?;
        writer.push(value.as_bytes())?;
        writer.push(b"\r\n")?;
    }
    writer.push(b"Content-Length: ")?;
    writer.push_usize(body.len())?;
    writer.push(b"\r\n")?;
    if let Some(kind) = checksum {
        writer.push(b"X-Checksum: ")?;
        writer.push(kind.label().as_bytes())?;
        writer.push(b"=")?;
        writer.push_hex(kind.compute(body), kind.hex_digits())?;
        writer.push(b"\r\n")?;
    }
    writer.push(b"\r\n")?;
    writer.push(body)?;
    Ok(())
}

pub struct RequestBuilder<'a> {
    method: &'a str,
    target: &'a str,
    version: HttpVersion,
    headers: HeaderStore<'a>,
    body: &'a [u8],
    checksum: Option<ChecksumKind>,
}

impl<'a> RequestBuilder<'a> {
    pub const fn new(method: &'a str, target: &'a str) -> Self {
        Self {
            method,
            target,
            version: HttpVersion::Http11,
            headers: HeaderStore::new(),
            body: &[],
            checksum: None,
        }
    }

    #[must_use]
    pub const fn version(mut self, version: HttpVersion) -> Self {
        self.version = version;
        self
    }

    #[must_use]
    pub fn header(mut self, name: &'a str, value: &'a str) -> Self {
        self.headers.push(name, value);
        self
    }

    #[must_use]
    pub const fn body(mut self, body: &'a [u8]) -> Self {
        self.body = body;
        self
    }

    #[must_use]
    pub const fn checksum(mut self, kind: ChecksumKind) -> Self {
        self.checksum = Some(kind);
        self
    }

    pub fn write_to<'b>(&self, buf: &'b mut [u8]) -> Result<&'b [u8], ProtoError> {
        validate_token(self.method)?;
        validate_request_target(self.target)?;
        let mut writer = Writer::new(buf);
        writer.push(self.method.as_bytes())?;
        writer.push_byte(b' ')?;
        writer.push(self.target.as_bytes())?;
        writer.push_byte(b' ')?;
        writer.push(self.version.as_str().as_bytes())?;
        writer.push(b"\r\n")?;
        write_headers(&mut writer, &self.headers, self.body, self.checksum)?;
        Ok(&writer.buf[..writer.pos])
    }
}

pub struct ResponseBuilder<'a> {
    status: u16,
    reason: &'a str,
    version: HttpVersion,
    headers: HeaderStore<'a>,
    body: &'a [u8],
    checksum: Option<ChecksumKind>,
}

impl<'a> ResponseBuilder<'a> {
    pub const fn new(status: u16, reason: &'a str) -> Self {
        Self {
            status,
            reason,
            version: HttpVersion::Http11,
            headers: HeaderStore::new(),
            body: &[],
            checksum: None,
        }
    }

    #[must_use]
    pub const fn version(mut self, version: HttpVersion) -> Self {
        self.version = version;
        self
    }

    #[must_use]
    pub fn header(mut self, name: &'a str, value: &'a str) -> Self {
        self.headers.push(name, value);
        self
    }

    #[must_use]
    pub const fn body(mut self, body: &'a [u8]) -> Self {
        self.body = body;
        self
    }

    #[must_use]
    pub const fn checksum(mut self, kind: ChecksumKind) -> Self {
        self.checksum = Some(kind);
        self
    }

    pub fn write_to<'b>(&self, buf: &'b mut [u8]) -> Result<&'b [u8], ProtoError> {
        if !(100..=999).contains(&self.status) {
            return Err(ProtoError::Invalid("invalid status code"));
        }
        validate_reason(self.reason)?;
        let mut writer = Writer::new(buf);
        writer.push(self.version.as_str().as_bytes())?;
        writer.push_byte(b' ')?;
        writer.push_usize(usize::from(self.status))?;
        writer.push_byte(b' ')?;
        writer.push(self.reason.as_bytes())?;
        writer.push(b"\r\n")?;
        write_headers(&mut writer, &self.headers, self.body, self.checksum)?;
        Ok(&writer.buf[..writer.pos])
    }
}
