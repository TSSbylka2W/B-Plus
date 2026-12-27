use super::{ParseResult, Parser};
use crate::ast::Attribute;
use bpc_lexer::TokenKind;

impl Parser {
    pub(crate) fn parse_inner_attributes(&mut self) -> ParseResult<(bool, bool)> {
        let mut forbid_unsafe = false;
        let mut allow_legacy_style = false;
        while self.at(TokenKind::Hash)
            && matches!(self.kind_at(1), TokenKind::Bang | TokenKind::ExclMark)
        {
            self.advance();
            self.advance();
            self.expect(TokenKind::LBracket, "expected [ after #!")?;
            let (name, _) = self.expect_name("inner attribute needs a name")?;
            if name == "forbid" {
                self.expect(TokenKind::LParen, "expected ( after forbid")?;
                let (item, span) = self.expect_name("forbid needs a lint name")?;
                if item == "unsafe" || item == "unsafe_code" {
                    forbid_unsafe = true;
                } else {
                    self.error(
                        span,
                        format!("unknown forbidden lint `{item}`"),
                        "use #![forbid(unsafe)] or #![forbid(unsafe_code)]",
                    );
                    return Err(());
                }
                self.expect(TokenKind::RParen, "expected ) after forbid lint")?;
            } else if name == "allow_legacy_style" {
                allow_legacy_style = true;
            } else if self.eat(TokenKind::LParen).is_some() {
                while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
                    self.advance();
                }
                self.expect(TokenKind::RParen, "expected ) after inner attribute")?;
            }
            self.expect(TokenKind::RBracket, "expected ] after inner attribute")?;
        }
        Ok((forbid_unsafe, allow_legacy_style))
    }

    pub(crate) fn parse_attributes(&mut self) -> ParseResult<Vec<Attribute>> {
        let mut attributes = Vec::new();
        while self.at(TokenKind::Hash) {
            let start = self.advance().start();
            self.expect(TokenKind::LBracket, "expected [ after #")?;
            let (name, _) = self.expect_name("attribute needs a name")?;
            let arg = if self.eat(TokenKind::LParen).is_some() {
                let mut values = Vec::new();
                loop {
                    values.push(self.parse_attribute_value()?);
                    if self.eat(TokenKind::Comma).is_none() {
                        break;
                    }
                }
                self.expect(TokenKind::RParen, "expected ) after attribute argument")?;
                Some(values.join(","))
            } else {
                None
            };
            self.expect(TokenKind::RBracket, "expected ] after attribute")?;
            attributes.push(Attribute {
                name,
                arg,
                span: self.span(start),
            });
        }
        Ok(attributes)
    }

    fn parse_attribute_value(&mut self) -> ParseResult<String> {
        let token = self.peek();
        let text = match token.kind() {
            TokenKind::Identifier | TokenKind::IntLiteral => {
                self.advance();
                self.text(token).to_owned()
            }
            other => {
                self.error_at(
                    token,
                    format!("expected attribute argument, found {}", other.name()),
                    "use an identifier or integer such as C or 16",
                );
                return Err(());
            }
        };
        if token.kind() == TokenKind::Identifier && self.eat(TokenKind::LParen).is_some() {
            let mut inner = Vec::new();
            if !self.at(TokenKind::RParen) {
                loop {
                    inner.push(self.parse_attribute_value()?);
                    if self.eat(TokenKind::Comma).is_none() {
                        break;
                    }
                }
            }
            self.expect(TokenKind::RParen, "expected ) after attribute argument")?;
            return Ok(format!("{text}({})", inner.join(",")));
        }
        Ok(text)
    }
}
