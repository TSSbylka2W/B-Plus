use super::ty::ConstExpr;
use super::type_text::TypeText;

impl TypeText<'_> {
    pub(super) fn atom(&mut self) -> Option<ConstExpr> {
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

    pub(super) fn const_expr(&mut self) -> Option<ConstExpr> {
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
}
