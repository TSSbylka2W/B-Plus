use std::fmt::Write as _;

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Obj(Vec<(String, Self)>),
    Other,
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Obj(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn str(&self) -> Option<&str> {
        match self {
            Self::Str(text) => Some(text),
            _ => None,
        }
    }
}

pub fn parse(input: &str) -> Result<Value, String> {
    let mut parser = Parser {
        bytes: input.as_bytes(),
        index: 0,
    };
    parser.skip();
    let value = parser.value()?;
    parser.skip();
    if parser.index == parser.bytes.len() {
        Ok(value)
    } else {
        Err("unexpected trailing JSON input".to_owned())
    }
}

pub fn escape(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if u32::from(control) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(control));
            }
            regular => out.push(regular),
        }
    }
    out
}

struct Parser<'a> {
    bytes: &'a [u8],
    index: usize,
}

impl Parser<'_> {
    fn skip(&mut self) {
        while self
            .bytes
            .get(self.index)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            self.index += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.index).copied()
    }

    fn value(&mut self) -> Result<Value, String> {
        self.skip();
        let byte = self
            .peek()
            .ok_or_else(|| "unexpected end of JSON".to_owned())?;
        self.index += 1;
        match byte {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => self.string().map(Value::Str),
            b't' => self.bool_literal("rue", true),
            b'f' => self.bool_literal("alse", false),
            b'n' => self.keyword("ull"),
            b'-' | b'0'..=b'9' => Ok(self.number()),
            other => Err(format!("unexpected byte {other} in JSON")),
        }
    }

    fn keyword(&mut self, text: &str) -> Result<Value, String> {
        let end = self.index.saturating_add(text.len());
        if self.bytes.get(self.index..end) != Some(text.as_bytes()) {
            return Err(format!("invalid JSON literal, expected `{text}`"));
        }
        self.index = end;
        Ok(Value::Other)
    }

    fn bool_literal(&mut self, text: &str, value: bool) -> Result<Value, String> {
        let _ = self.keyword(text)?;
        Ok(Value::Bool(value))
    }

    fn number(&mut self) -> Value {
        let start = self.index.saturating_sub(1);
        while self
            .peek()
            .is_some_and(|byte| byte.is_ascii_digit() || matches!(byte, b'+' | b'.' | b'e' | b'E'))
        {
            self.index += 1;
        }
        let text = std::str::from_utf8(self.bytes.get(start..self.index).unwrap_or_default())
            .unwrap_or_default();
        text.parse::<i64>().map_or(Value::Other, Value::Int)
    }

    fn string(&mut self) -> Result<String, String> {
        let mut out = String::new();
        loop {
            let byte = self
                .peek()
                .ok_or_else(|| "unterminated JSON string".to_owned())?;
            self.index += 1;
            match byte {
                b'"' => return Ok(out),
                b'\\' => self.escape(&mut out)?,
                0..=0x1f => return Err("control byte in JSON string".to_owned()),
                0x20..=0x7f => out.push(char::from(byte)),
                _ => {
                    self.index -= 1;
                    let rest =
                        std::str::from_utf8(self.bytes.get(self.index..).unwrap_or_default())
                            .map_err(|_| "invalid UTF-8 in JSON".to_owned())?;
                    let character = rest
                        .chars()
                        .next()
                        .ok_or_else(|| "invalid UTF-8 in JSON".to_owned())?;
                    out.push(character);
                    self.index += character.len_utf8();
                }
            }
        }
    }

    fn escape(&mut self, out: &mut String) -> Result<(), String> {
        let byte = self
            .peek()
            .ok_or_else(|| "unterminated JSON escape".to_owned())?;
        self.index += 1;
        let character = match byte {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'b' => '\u{0008}',
            b'f' => '\u{000c}',
            b'u' => self.unicode()?,
            _ => return Err("invalid JSON escape".to_owned()),
        };
        out.push(character);
        Ok(())
    }

    fn unicode(&mut self) -> Result<char, String> {
        let end = self.index.saturating_add(4);
        let hex = self
            .bytes
            .get(self.index..end)
            .and_then(|raw| std::str::from_utf8(raw).ok())
            .ok_or_else(|| "short unicode escape in JSON".to_owned())?;
        let value = u32::from_str_radix(hex, 16)
            .map_err(|_| "invalid unicode escape in JSON".to_owned())?;
        self.index = end;
        char::from_u32(value).ok_or_else(|| "invalid unicode scalar in JSON".to_owned())
    }

    fn array(&mut self) -> Result<Value, String> {
        self.skip();
        if self.peek() == Some(b']') {
            self.index += 1;
            return Ok(Value::Other);
        }
        loop {
            let _ = self.value()?;
            self.skip();
            match self.peek() {
                Some(b',') => self.index += 1,
                Some(b']') => {
                    self.index += 1;
                    return Ok(Value::Other);
                }
                _ => return Err("expected `,` or `]` in JSON array".to_owned()),
            }
        }
    }

    fn object(&mut self) -> Result<Value, String> {
        let mut entries = Vec::new();
        self.skip();
        if self.peek() == Some(b'}') {
            self.index += 1;
            return Ok(Value::Obj(entries));
        }
        loop {
            self.skip();
            if self.peek() != Some(b'"') {
                return Err("expected JSON object key".to_owned());
            }
            self.index += 1;
            let key = self.string()?;
            self.skip();
            if self.peek() != Some(b':') {
                return Err("expected `:` in JSON object".to_owned());
            }
            self.index += 1;
            entries.push((key, self.value()?));
            self.skip();
            match self.peek() {
                Some(b',') => self.index += 1,
                Some(b'}') => {
                    self.index += 1;
                    return Ok(Value::Obj(entries));
                }
                _ => return Err("expected `,` or `}` in JSON object".to_owned()),
            }
        }
    }
}
