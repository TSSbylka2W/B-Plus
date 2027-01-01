use super::{
    Attribute, FIELDS, Field, Item, ItemKind, ParseResult, Parser, Spec, TokenKind, int_keyword,
};
impl Parser {
    pub(crate) fn soa_start(&self, column: bool) -> bool {
        if self.at(TokenKind::Colon)
            || self.at(TokenKind::LBracket)
            || (column && self.at(TokenKind::LParen))
        {
            return true;
        }
        if !self.at(TokenKind::LBrace) {
            return false;
        }
        let next = self.peek_at(1);
        next.kind() == TokenKind::Identifier && {
            let word = self.text(next);
            word == "size" || FIELDS.contains(&word)
        }
    }

    fn soa_count(&mut self, allow_parens: bool) -> ParseResult<Option<usize>> {
        let close = if self.eat(TokenKind::Colon).is_some() {
            return self.soa_count_value(None);
        } else if self.eat(TokenKind::LBracket).is_some() {
            Some(TokenKind::RBracket)
        } else if allow_parens && self.eat(TokenKind::LParen).is_some() {
            Some(TokenKind::RParen)
        } else {
            None
        };
        let Some(close) = close else {
            return Ok(None);
        };
        self.soa_count_value(Some(close))
    }

    fn soa_count_value(&mut self, close: Option<TokenKind>) -> ParseResult<Option<usize>> {
        let raw = super::super::neuro::parse_signed_int(self)?;
        if let Some(close) = close {
            self.expect(close, "expected closing delimiter after column size")?;
        }
        let count = usize::try_from(raw)
            .ok()
            .filter(|value| (1..=1_000_000).contains(value));
        if let Some(count) = count {
            return Ok(Some(count));
        }
        let span = self.peek().span();
        self.error(
            span,
            "column size is out of range".to_owned(),
            "use 1..=1000000",
        );
        Err(())
    }

    fn soa_expr_text(&mut self) -> ParseResult<String> {
        let expr = self.with_struct_literal(false, Self::parse_expr)?;
        Ok(self
            .source
            .get(expr.span.start() as usize..expr.span.end() as usize)
            .unwrap_or("0")
            .trim()
            .to_owned())
    }

    fn soa_field(&mut self, name: &str) -> ParseResult<Field> {
        let mut parsed: Option<Field> = None;
        let mut init = None;
        if self.eat(TokenKind::Colon).is_some() {
            if int_keyword(self.kind()) {
                let ty = self.parse_type()?;
                parsed = Field::from_type(&ty);
                if self.eat(TokenKind::Eq).is_some() {
                    init = Some(self.soa_expr_text()?);
                }
            } else {
                init = Some(self.soa_expr_text()?);
            }
        } else if int_keyword(self.kind()) {
            let ty = self.parse_type()?;
            parsed = Field::from_type(&ty);
            if self.eat(TokenKind::Eq).is_some() {
                init = Some(self.soa_expr_text()?);
            }
        } else if self.eat(TokenKind::Eq).is_some() {
            init = Some(self.soa_expr_text()?);
        } else {
            let span = self.peek().span();
            self.error(
                span,
                format!("expected value or type for `{name}`"),
                "write `threshold: i16 = 12` or `threshold: 12`",
            );
            return Err(());
        }
        let mut field = parsed.unwrap_or_else(|| Field::default_for(name));
        if let Some(text) = init {
            field.init = text;
        }
        Ok(field)
    }

    fn soa_body(&mut self, mut count: Option<usize>) -> ParseResult<Spec> {
        self.expect(TokenKind::LBrace, "expected { before column fields")?;
        let mut spec = Spec::defaults();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated column body")?;
            }
            let (name, span) = self.expect_name("column field needs a name")?;
            if name == "size" {
                let _ = self.eat(TokenKind::Colon);
                let raw = super::super::neuro::parse_signed_int(self)?;
                let Some(size) = usize::try_from(raw)
                    .ok()
                    .filter(|v| (1..=1_000_000).contains(v))
                else {
                    self.error(
                        span,
                        "column size is out of range".to_owned(),
                        "use 1..=1000000",
                    );
                    return Err(());
                };
                count = Some(size);
            } else {
                let field = self.soa_field(&name)?;
                let Some(slot) = spec.slot(&name) else {
                    self.error(
                        span,
                        format!("unknown column field `{name}`"),
                        "use potential, threshold, refractory, last_update_tick or size",
                    );
                    return Err(());
                };
                *slot = field;
            }
            let _ = self.eat(TokenKind::Comma);
            let _ = self.eat(TokenKind::Semicolon);
        }
        self.expect(TokenKind::RBrace, "expected } after column fields")?;
        spec.count = count.unwrap_or(spec.count);
        Ok(spec)
    }

    pub(crate) fn parse_soa_declaration(
        &mut self,
        kind: &str,
        name: &str,
        start: u32,
    ) -> ParseResult<Vec<Item>> {
        let count = self.soa_count(kind == "column")?;
        let spec = self.soa_body(count)?;
        let source = spec.render(name, kind);
        let mut items = self.inject_neuro_source(&source)?;
        let span = self.span(start);
        let soa = Attribute {
            name: "neuro_soa".to_owned(),
            arg: Some(format!("{kind}|{name}|{}", spec.count)),
            span,
        };
        for item in &mut items {
            let ItemKind::Function(function) = &mut item.kind else {
                continue;
            };
            function.attributes.push(soa.clone());
            let (attr, arg) = if kind == "soma" {
                let index = self.neuro_somas.len();
                self.neuro_somas.push(function.name.clone());
                ("neuro_soma", format!("{index}|{}", spec.count))
            } else {
                ("neuro_column", format!("{name}|{}", spec.count))
            };
            function.attributes.push(Attribute {
                name: attr.to_owned(),
                arg: Some(arg),
                span,
            });
        }
        if items.is_empty() {
            self.error(
                span,
                "failed to generate column arrays".to_owned(),
                "check column fields",
            );
            return Err(());
        }
        Ok(items)
    }
}
