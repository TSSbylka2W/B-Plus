#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TypeExpr {
    Named(String),
    Array {
        length: Option<u64>,
        element: Box<Self>,
    },
    Reference(Box<Self>),
    MutableReference(Box<Self>),
    Pointer(Box<Self>),
}

impl TypeExpr {
    #[must_use]
    pub fn render(&self) -> String {
        match self {
            Self::Named(name) => name.clone(),
            Self::Pointer(inner) => format!("*{}", inner.render()),
            Self::Reference(inner) => format!("&{}", inner.render()),
            Self::MutableReference(inner) => format!("&mut {}", inner.render()),
            Self::Array { length, element } => {
                let size = length.map_or_else(String::new, |value| value.to_string());
                format!("[{size}]{}", element.render())
            }
        }
    }

    #[must_use]
    pub fn parse_text(text: &str) -> Option<Self> {
        let mut parser = TypeText {
            bytes: text.as_bytes(),
            pos: 0,
        };
        let ty = parser.ty()?;
        parser.ws();
        if parser.pos == parser.bytes.len() {
            Some(ty)
        } else {
            None
        }
    }
}

struct TypeText<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl TypeText<'_> {
    fn ws(&mut self) {
        while self
            .bytes
            .get(self.pos)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.pos += 1;
        }
    }

    fn starts_with(&self, text: &[u8]) -> bool {
        self.bytes
            .get(self.pos..self.pos.saturating_add(text.len()))
            .is_some_and(|slice| slice == text)
    }

    fn ty(&mut self) -> Option<TypeExpr> {
        self.ws();
        match *self.bytes.get(self.pos)? {
            b'*' => {
                self.pos += 1;
                Some(TypeExpr::Pointer(Box::new(self.ty()?)))
            }
            b'&' => {
                self.pos += 1;
                self.ws();
                let mutable = self.starts_with(b"mut")
                    && !self
                        .bytes
                        .get(self.pos.saturating_add(3))
                        .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
                if mutable {
                    self.pos += 3;
                }
                let inner = Box::new(self.ty()?);
                Some(if mutable {
                    TypeExpr::MutableReference(inner)
                } else {
                    TypeExpr::Reference(inner)
                })
            }
            b'[' => {
                self.pos += 1;
                let start = self.pos;
                while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                    self.pos += 1;
                }
                let digits = std::str::from_utf8(self.bytes.get(start..self.pos)?).ok()?;
                let length = if digits.is_empty() {
                    None
                } else {
                    Some(digits.parse::<u64>().ok()?)
                };
                if self.bytes.get(self.pos) != Some(&b']') {
                    return None;
                }
                self.pos += 1;
                let element = Box::new(self.ty()?);
                Some(TypeExpr::Array { length, element })
            }
            _ => self.named(),
        }
    }

    fn named(&mut self) -> Option<TypeExpr> {
        let start = self.pos;
        while self
            .bytes
            .get(self.pos)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b':')
        {
            self.pos += 1;
        }
        let base = std::str::from_utf8(self.bytes.get(start..self.pos)?).ok()?;
        if base.is_empty() {
            return None;
        }
        self.ws();
        if self.bytes.get(self.pos) != Some(&b'<') {
            return Some(TypeExpr::Named(base.to_owned()));
        }
        self.pos += 1;
        let mut args = Vec::new();
        loop {
            args.push(self.ty()?.render());
            self.ws();
            match self.bytes.get(self.pos) {
                Some(b',') => self.pos += 1,
                Some(b'>') => {
                    self.pos += 1;
                    break;
                }
                _ => return None,
            }
        }
        Some(TypeExpr::Named(format!("{base}<{}>", args.join(","))))
    }
}
