use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Arr(Vec<Self>),
    Obj(Vec<(String, Self)>),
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

    pub fn int(&self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(*value),
            _ => None,
        }
    }

    pub fn arr(&self) -> Option<&[Self]> {
        match self {
            Self::Arr(items) => Some(items),
            _ => None,
        }
    }
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if u32::from(ch) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(ch));
            }
            ch => out.push(ch),
        }
    }
    out
}

pub fn render(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(true) => "true".to_owned(),
        Value::Bool(false) => "false".to_owned(),
        Value::Int(number) => number.to_string(),
        Value::Str(text) => format!("\"{}\"", escape(text)),
        Value::Arr(items) => {
            let body: Vec<String> = items.iter().map(render).collect();
            format!("[{}]", body.join(","))
        }
        Value::Obj(entries) => {
            let body: Vec<String> = entries
                .iter()
                .map(|(key, item)| format!("\"{}\":{}", escape(key), render(item)))
                .collect();
            format!("{{{}}}", body.join(","))
        }
    }
}

pub fn parse(input: &str) -> Result<Value, String> {
    let mut parser = Parser {
        input,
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
    input: &'a str,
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
        match byte {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => self.string().map(Value::Str),
            b't' => self.keyword("rue", Value::Bool(true)),
            b'f' => self.keyword("alse", Value::Bool(false)),
            b'n' => self.keyword("ull", Value::Null),
            b'-' | b'0'..=b'9' => Ok(self.number()),
            other => Err(format!("unexpected byte {other} in JSON")),
        }
    }

    fn keyword(&mut self, rest: &str, value: Value) -> Result<Value, String> {
        self.index += 1;
        let end = self.index.saturating_add(rest.len());
        if self.input.get(self.index..end) != Some(rest) {
            return Err("invalid JSON literal".to_owned());
        }
        self.index = end;
        Ok(value)
    }

    fn number(&mut self) -> Value {
        let start = self.index;
        while self.peek().is_some_and(|byte| {
            byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E')
        }) {
            self.index += 1;
        }
        self.input
            .get(start..self.index)
            .and_then(|text| text.parse::<i64>().ok())
            .map_or(Value::Null, Value::Int)
    }

    fn string(&mut self) -> Result<String, String> {
        self.index += 1;
        let mut out = String::new();
        let mut chunk_start = self.index;
        loop {
            let byte = self
                .peek()
                .ok_or_else(|| "unterminated JSON string".to_owned())?;
            match byte {
                b'"' => {
                    self.append_chunk(&mut out, chunk_start);
                    self.index += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.append_chunk(&mut out, chunk_start);
                    self.index += 1;
                    self.escape(&mut out)?;
                    chunk_start = self.index;
                }
                0..=0x1f => return Err("control byte in JSON string".to_owned()),
                _ => self.index += 1,
            }
        }
    }

    fn append_chunk(&self, out: &mut String, start: usize) {
        if let Some(chunk) = self.input.get(start..self.index) {
            out.push_str(chunk);
        }
    }

    fn escape(&mut self, out: &mut String) -> Result<(), String> {
        let byte = self
            .peek()
            .ok_or_else(|| "unterminated JSON escape".to_owned())?;
        self.index += 1;
        match byte {
            b'"' => out.push('"'),
            b'\\' => out.push('\\'),
            b'/' => out.push('/'),
            b'b' => out.push('\u{8}'),
            b'f' => out.push('\u{c}'),
            b'n' => out.push('\n'),
            b'r' => out.push('\r'),
            b't' => out.push('\t'),
            b'u' => {
                let code = self.hex4()?;
                out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
            }
            _ => return Err("invalid JSON escape".to_owned()),
        }
        Ok(())
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let end = self.index.saturating_add(4);
        let text = self
            .input
            .get(self.index..end)
            .ok_or_else(|| "short unicode escape".to_owned())?;
        let value =
            u32::from_str_radix(text, 16).map_err(|_| "invalid unicode escape".to_owned())?;
        self.index = end;
        Ok(value)
    }

    fn array(&mut self) -> Result<Value, String> {
        self.index += 1;
        let mut items = Vec::new();
        self.skip();
        if self.peek() == Some(b']') {
            self.index += 1;
            return Ok(Value::Arr(items));
        }
        loop {
            items.push(self.value()?);
            self.skip();
            match self.peek() {
                Some(b',') => self.index += 1,
                Some(b']') => {
                    self.index += 1;
                    return Ok(Value::Arr(items));
                }
                _ => return Err("expected `,` or `]` in array".to_owned()),
            }
        }
    }

    fn object(&mut self) -> Result<Value, String> {
        self.index += 1;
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
            let key = self.string()?;
            self.skip();
            if self.peek() != Some(b':') {
                return Err("expected `:` in JSON object".to_owned());
            }
            self.index += 1;
            let value = self.value()?;
            entries.push((key, value));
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
