#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Array(Vec<Self>),
    Object(Vec<(String, Self)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Self> {
        let Self::Object(entries) = self else {
            return None;
        };
        entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(value) => Some(value),
            _ => None,
        }
    }

    pub fn object(entries: Vec<(&str, Self)>) -> Self {
        Self::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Self::Int(value) => {
                use std::fmt::Write as _;
                let _ = write!(out, "{value}");
            }
            Self::Str(value) => write_escaped(out, value),
            Self::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Self::Object(entries) => {
                out.push('{');
                for (index, (key, value)) in entries.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    write_escaped(out, key);
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }
}

fn write_escaped(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if u32::from(control) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", u32::from(control));
            }
            regular => out.push(regular),
        }
    }
    out.push('"');
}

pub fn parse(input: &str) -> Result<Json, String> {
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

    fn take(&mut self, expected: u8) -> Result<(), String> {
        if self.peek() == Some(expected) {
            self.index += 1;
            Ok(())
        } else {
            Err(format!("expected `{}` in JSON", char::from(expected)))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.skip();
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string().map(Json::Str),
            Some(b't') => self.literal("true", Json::Bool(true)),
            Some(b'f') => self.literal("false", Json::Bool(false)),
            Some(b'n') => self.literal("null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(other) => Err(format!("unexpected byte {other} in JSON")),
            None => Err("unexpected end of JSON".to_owned()),
        }
    }

    fn literal(&mut self, text: &str, value: Json) -> Result<Json, String> {
        if self.bytes.get(self.index..self.index + text.len()) == Some(text.as_bytes()) {
            self.index += text.len();
            Ok(value)
        } else {
            Err(format!("invalid JSON literal, expected `{text}`"))
        }
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.index;
        if self.peek() == Some(b'-') {
            self.index += 1;
        }
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.index += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.index])
            .map_err(|_| "invalid number in JSON".to_owned())?;
        text.parse::<i64>()
            .map(Json::Int)
            .map_err(|_| format!("invalid integer `{text}` in JSON"))
    }

    fn string(&mut self) -> Result<String, String> {
        self.take(b'"')?;
        let mut out = String::new();
        loop {
            let byte = self
                .peek()
                .ok_or_else(|| "unterminated JSON string".to_owned())?;
            self.index += 1;
            match byte {
                b'"' => return Ok(out),
                b'\\' => {
                    let escape = self
                        .peek()
                        .ok_or_else(|| "unterminated JSON escape".to_owned())?;
                    self.index += 1;
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'u' => out.push(self.unicode()?),
                        _ => return Err("invalid JSON escape".to_owned()),
                    }
                }
                control if control < 0x20 => return Err("control byte in JSON string".to_owned()),
                _ => {
                    if byte < 0x80 {
                        out.push(char::from(byte));
                    } else {
                        self.index -= 1;
                        let rest = std::str::from_utf8(&self.bytes[self.index..])
                            .map_err(|_| "invalid UTF-8 in JSON string".to_owned())?;
                        let character = rest
                            .chars()
                            .next()
                            .ok_or_else(|| "invalid UTF-8 in JSON string".to_owned())?;
                        out.push(character);
                        self.index += character.len_utf8();
                    }
                }
            }
        }
    }

    fn unicode(&mut self) -> Result<char, String> {
        let end = self.index + 4;
        let hex = self
            .bytes
            .get(self.index..end)
            .ok_or_else(|| "short unicode escape in JSON".to_owned())?;
        let text = std::str::from_utf8(hex).map_err(|_| "invalid unicode escape".to_owned())?;
        let value = u32::from_str_radix(text, 16)
            .map_err(|_| "invalid unicode escape in JSON".to_owned())?;
        self.index = end;
        char::from_u32(value).ok_or_else(|| "invalid unicode scalar in JSON".to_owned())
    }

    fn array(&mut self) -> Result<Json, String> {
        self.take(b'[')?;
        let mut items = Vec::new();
        self.skip();
        if self.peek() == Some(b']') {
            self.index += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip();
            match self.peek() {
                Some(b',') => self.index += 1,
                Some(b']') => {
                    self.index += 1;
                    return Ok(Json::Array(items));
                }
                _ => return Err("expected `,` or `]` in JSON array".to_owned()),
            }
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.take(b'{')?;
        let mut entries = Vec::new();
        self.skip();
        if self.peek() == Some(b'}') {
            self.index += 1;
            return Ok(Json::Object(entries));
        }
        loop {
            self.skip();
            let key = self.string()?;
            self.skip();
            self.take(b':')?;
            let value = self.value()?;
            entries.push((key, value));
            self.skip();
            match self.peek() {
                Some(b',') => self.index += 1,
                Some(b'}') => {
                    self.index += 1;
                    return Ok(Json::Object(entries));
                }
                _ => return Err("expected `,` or `}` in JSON object".to_owned()),
            }
        }
    }
}
