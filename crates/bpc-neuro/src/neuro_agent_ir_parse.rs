use super::neuro_agent_ir::IrExpr;


fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn tokenize(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0_usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_whitespace() {
            index = index.saturating_add(1);
            continue;
        }
        if is_ident_start(byte) {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index = index.saturating_add(1);
            }
            if let Some(piece) = text.get(start..index) {
                out.push(piece.to_owned());
            }
            continue;
        }
        if byte.is_ascii_digit() {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index = index.saturating_add(1);
            }
            if let Some(piece) = text.get(start..index) {
                out.push(piece.to_owned());
            }
            continue;
        }
        let pair = text.get(index..index.saturating_add(2));
        if let Some(op) = pair
            && matches!(
                op,
                "<=" | ">=" | "==" | "!=" | "&&" | "||" | "<<" | ">>"
            )
        {
            out.push(op.to_owned());
            index = index.saturating_add(2);
            continue;
        }
        if matches!(
            byte,
            b'+' | b'-'
                | b'*'
                | b'/'
                | b'%'
                | b'<'
                | b'>'
                | b'!'
                | b'&'
                | b'|'
                | b'^'
                | b'~'
                | b'('
                | b')'
                | b','
                | b'.'
                | b'['
                | b']'
        ) {
            out.push(char::from(byte).to_string());
        }
        index = index.saturating_add(1);
    }
    out
}

struct ExprParser {
    tokens: Vec<String>,
    pos: usize,
}

impl ExprParser {
    fn new(tokens: Vec<String>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.pos).map(String::as_str)
    }

    fn take(&mut self) -> Option<String> {
        let token = self.tokens.get(self.pos).cloned()?;
        self.pos = self.pos.saturating_add(1);
        Some(token)
    }

    fn binary(&mut self, ops: &[&str], next: fn(&mut Self) -> Option<IrExpr>) -> Option<IrExpr> {
        let mut left = next(self)?;
        while let Some(op) = self.peek().map(str::to_owned)
            && ops.contains(&op.as_str())
        {
            self.pos = self.pos.saturating_add(1);
            let right = next(self)?;
            left = IrExpr::Binary(op, Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn parse_or(&mut self) -> Option<IrExpr> {
        self.binary(&["||"], Self::parse_and)
    }

    fn parse_and(&mut self) -> Option<IrExpr> {
        self.binary(&["&&"], Self::parse_bitor)
    }

    fn parse_bitor(&mut self) -> Option<IrExpr> {
        self.binary(&["|"], Self::parse_bitxor)
    }

    fn parse_bitxor(&mut self) -> Option<IrExpr> {
        self.binary(&["^"], Self::parse_bitand)
    }

    fn parse_bitand(&mut self) -> Option<IrExpr> {
        self.binary(&["&"], Self::parse_cmp)
    }

    fn parse_cmp(&mut self) -> Option<IrExpr> {
        self.binary(&["==", "!=", "<=", ">=", "<", ">"], Self::parse_shift)
    }

    fn parse_shift(&mut self) -> Option<IrExpr> {
        self.binary(&["<<", ">>"], Self::parse_add)
    }

    fn parse_add(&mut self) -> Option<IrExpr> {
        self.binary(&["+", "-"], Self::parse_mul)
    }

    fn parse_mul(&mut self) -> Option<IrExpr> {
        self.binary(&["*", "/", "%"], Self::parse_unary)
    }

    fn parse_unary(&mut self) -> Option<IrExpr> {
        if let Some(op) = self.peek()
            && matches!(op, "-" | "!" | "~" | "*" | "&")
        {
            let op = self.take()?;
            let inner = self.parse_unary()?;
            return Some(IrExpr::Unary(op, Box::new(inner)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Option<IrExpr> {
        let token = self.take()?;
        if token == "(" {
            let inner = self.parse_or()?;
            if self.take().as_deref() != Some(")") {
                return None;
            }
            return self.parse_postfix(inner);
        }
        if token == "," || token == ")" || token == "]" {
            return None;
        }
        let mut expr = if let Ok(value) = token.parse::<i64>() {
            IrExpr::Int(value)
        } else if token == "true" || token == "false" {
            IrExpr::Bool(token == "true")
        } else if token.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
            return None;
        } else if self.peek() == Some("(") {
            self.pos = self.pos.saturating_add(1);
            let args = self.parse_args()?;
            IrExpr::Call(token, args)
        } else {
            IrExpr::Var(token)
        };
        expr = self.parse_postfix(expr)?;
        Some(expr)
    }

    fn parse_args(&mut self) -> Option<Vec<IrExpr>> {
        let mut args = Vec::new();
        while self.peek() != Some(")") {
            args.push(self.parse_or()?);
            if self.peek() == Some(",") {
                self.pos = self.pos.saturating_add(1);
            } else {
                break;
            }
        }
        (self.take().as_deref() == Some(")")).then_some(args)
    }

    fn parse_postfix(&mut self, mut expr: IrExpr) -> Option<IrExpr> {
        loop {
            if self.peek() == Some("[") {
                self.pos = self.pos.saturating_add(1);
                let index = self.parse_or()?;
                if self.take().as_deref() != Some("]") {
                    return None;
                }
                expr = IrExpr::Index(Box::new(expr), Box::new(index));
                continue;
            }
            if self.peek() == Some(".") {
                self.pos = self.pos.saturating_add(1);
                let field = self.take()?;
                if self.peek() == Some("(") {
                    self.pos = self.pos.saturating_add(1);
                    let args = self.parse_args()?;
                    expr = IrExpr::Method(Box::new(expr), field, args);
                } else {
                    expr = IrExpr::Field(Box::new(expr), field);
                }
                continue;
            }
            if self.peek() == Some("as") {
                self.pos = self.pos.saturating_add(1);
                let ty = self.take()?;
                expr = IrExpr::Cast(Box::new(expr), ty);
                continue;
            }
            return Some(expr);
        }
    }
}

pub fn parse_expr_text(text: &str) -> Option<IrExpr> {
    let tokens = tokenize(text);
    if tokens.is_empty() {
        return None;
    }
    let total = tokens.len();
    let mut parser = ExprParser::new(tokens);
    let expr = parser.parse_or()?;
    (parser.pos == total).then_some(expr)
}
