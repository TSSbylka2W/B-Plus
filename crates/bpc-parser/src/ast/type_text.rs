use super::ty::{ConstExpr, TypeExpr, valid_range_bounds};

pub(super) fn parse(text: &str) -> Option<TypeExpr> {
    let mut parser = TypeText {
        bytes: text.as_bytes(),
        pos: 0,
    };
    let ty = parser.ty()?;
    parser.ws();
    (parser.pos == parser.bytes.len()).then_some(ty)
}

pub fn parse_const_expr(text: &str) -> Option<ConstExpr> {
    let mut parser = TypeText {
        bytes: text.as_bytes(),
        pos: 0,
    };
    let expr = parser.const_expr()?;
    parser.ws();
    (parser.pos == parser.bytes.len()).then_some(expr)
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
            b'f' if self.starts_with(b"fn(") => self.function_type(),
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
            b'[' => self.array_type(),
            _ => self.named_or_range(),
        }
    }

    fn array_type(&mut self) -> Option<TypeExpr> {
        self.pos += 1;
        self.ws();
        let length = if self.bytes.get(self.pos) == Some(&b']') {
            None
        } else {
            let expr = self.const_expr()?;
            if let Some(value) = expr.as_const() {
                if value < 0 || u64::try_from(value).is_err() {
                    return None;
                }
                Some(value.to_string())
            } else {
                Some(expr.render())
            }
        };
        if self.bytes.get(self.pos) != Some(&b']') {
            return None;
        }
        self.pos += 1;
        let element = Box::new(self.ty()?);
        Some(TypeExpr::Array { length, element })
    }

    fn function_type(&mut self) -> Option<TypeExpr> {
        self.pos += 2;
        if self.bytes.get(self.pos) != Some(&b'(') {
            return None;
        }
        self.pos += 1;
        let mut params = Vec::new();
        self.ws();
        if self.bytes.get(self.pos) != Some(&b')') {
            loop {
                params.push(self.ty()?);
                self.ws();
                match self.bytes.get(self.pos) {
                    Some(b',') => {
                        self.pos += 1;
                        self.ws();
                    }
                    _ => break,
                }
            }
        }
        if self.bytes.get(self.pos) != Some(&b')') {
            return None;
        }
        self.pos += 1;
        self.ws();
        let ret = if self.starts_with(b"->") {
            self.pos += 2;
            Box::new(self.ty()?)
        } else {
            Box::new(TypeExpr::Named("void".to_owned()))
        };
        Some(TypeExpr::Function { params, ret })
    }

    fn named_or_range(&mut self) -> Option<TypeExpr> {
        let base = self.named()?;
        if self.bytes.get(self.pos) != Some(&b'[') {
            return Some(base);
        }
        let TypeExpr::Named(base) = base else {
            return None;
        };
        self.pos += 1;
        let lo = self.const_expr()?;
        self.ws();
        if !self.starts_with(b"..") {
            return None;
        }
        self.pos += 2;
        let hi = self.const_expr()?;
        self.ws();
        if self.bytes.get(self.pos) != Some(&b']') {
            return None;
        }
        self.pos += 1;
        valid_range_bounds(&base, &lo, &hi).then_some(TypeExpr::Range { base, lo, hi })
    }

    fn atom(&mut self) -> Option<ConstExpr> {
        if let Some(value) = self.integer() {
            return Some(ConstExpr::Const(value));
        }
        self.ws();
        let negative = self.bytes.get(self.pos) == Some(&b'-');
        if negative {
            self.pos += 1;
        }
        let start = self.pos;
        if !self
            .bytes
            .get(self.pos)
            .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
        {
            return None;
        }
        self.pos += 1;
        while self
            .bytes
            .get(self.pos)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        {
            self.pos += 1;
        }
        let name = std::str::from_utf8(self.bytes.get(start..self.pos)?).ok()?;
        Some(ConstExpr::Param {
            negative,
            name: name.to_owned(),
        })
    }

    fn const_expr(&mut self) -> Option<ConstExpr> {
        let first = self.atom()?;
        self.ws();
        let add = match self.bytes.get(self.pos) {
            Some(b'+') => Some(true),
            Some(b'-') => Some(false),
            _ => None,
        };
        let Some(add) = add else {
            return Some(first);
        };
        self.pos += 1;
        let right = self.atom()?;
        self.ws();
        ConstExpr::combine(first, right, add)
    }

    fn integer(&mut self) -> Option<i128> {
        self.ws();
        let start = self.pos;
        let negative = self.bytes.get(self.pos) == Some(&b'-');
        if negative {
            self.pos += 1;
        }
        let radix = if self.starts_with(b"0x") || self.starts_with(b"0X") {
            self.pos += 2;
            16
        } else if self.starts_with(b"0b") || self.starts_with(b"0B") {
            self.pos += 2;
            2
        } else if self.starts_with(b"0o") || self.starts_with(b"0O") {
            self.pos += 2;
            8
        } else {
            10
        };
        let digits = self.pos;
        while self.bytes.get(self.pos).is_some_and(|byte| match radix {
            16 => byte.is_ascii_hexdigit(),
            10 => byte.is_ascii_digit(),
            8 => (b'0'..=b'7').contains(byte),
            _ => matches!(byte, b'0' | b'1'),
        }) {
            self.pos += 1;
        }
        if self.pos == digits {
            self.pos = start;
            return None;
        }
        let raw = std::str::from_utf8(self.bytes.get(digits..self.pos)?).ok()?;
        let text = if negative {
            format!("-{raw}")
        } else {
            raw.to_owned()
        };
        i128::from_str_radix(&text, radix).ok()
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
            self.ws();
            let start = self.pos;
            while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                self.pos += 1;
            }
            if self.pos > start && self.bytes.get(self.pos) != Some(&b'<') {
                let text = std::str::from_utf8(self.bytes.get(start..self.pos)?).ok()?;
                args.push(text.to_owned());
            } else {
                self.pos = start;
                args.push(self.ty()?.render());
            }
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
