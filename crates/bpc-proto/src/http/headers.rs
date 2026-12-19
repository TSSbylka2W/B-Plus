use crate::ProtoError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Header<'a> {
    pub name: &'a str,
    pub value: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Headers<'a> {
    raw: &'a str,
}

impl<'a> Headers<'a> {
    pub fn parse(raw: &'a str) -> Result<Self, ProtoError> {
        if !raw.is_empty() {
            for line in raw.split("\r\n") {
                validate_header_line(line)?;
            }
        }
        Ok(Self { raw })
    }

    pub fn get(&self, name: &str) -> Option<&'a str> {
        self.iter()
            .find(|header| header.name.eq_ignore_ascii_case(name))
            .map(|header| header.value)
    }

    pub fn iter(self) -> HeaderIter<'a> {
        HeaderIter { rest: self.raw }
    }

    pub fn count_name(&self, name: &str) -> usize {
        self.iter()
            .filter(|header| header.name.eq_ignore_ascii_case(name))
            .count()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HeaderIter<'a> {
    rest: &'a str,
}

impl<'a> Iterator for HeaderIter<'a> {
    type Item = Header<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let (line, rest) = match self.rest.split_once("\r\n") {
            Some((line, rest)) => (line, rest),
            None => (self.rest, ""),
        };
        self.rest = rest;
        let (name, value) = line.split_once(':')?;
        Some(Header {
            name,
            value: value.trim_matches([' ', '\t']),
        })
    }
}

pub fn validate_header_line(line: &str) -> Result<Header<'_>, ProtoError> {
    let Some((name, value)) = line.split_once(':') else {
        return Err(ProtoError::Invalid("header without colon"));
    };
    validate_token(name)?;
    let value = value.trim_matches([' ', '\t']);
    validate_header_value(value)?;
    Ok(Header { name, value })
}

pub fn validate_token(text: &str) -> Result<(), ProtoError> {
    if text.is_empty() || !text.bytes().all(is_token_byte) {
        return Err(ProtoError::Invalid("invalid token"));
    }
    Ok(())
}

pub fn validate_header_value(value: &str) -> Result<(), ProtoError> {
    if value
        .bytes()
        .any(|byte| (byte < 0x20 && byte != b'\t') || byte == 0x7f)
    {
        return Err(ProtoError::Invalid("invalid header value"));
    }
    Ok(())
}

pub fn validate_reason(reason: &str) -> Result<(), ProtoError> {
    if reason.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
        return Err(ProtoError::Invalid("invalid reason phrase"));
    }
    Ok(())
}

pub fn validate_request_target(target: &str) -> Result<(), ProtoError> {
    if target.is_empty() || target.bytes().any(|byte| byte <= 0x20 || byte >= 0x7f) {
        return Err(ProtoError::Invalid("invalid request target"));
    }
    Ok(())
}

fn is_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}
