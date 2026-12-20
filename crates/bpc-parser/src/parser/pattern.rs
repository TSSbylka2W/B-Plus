use super::{ParseResult, Parser};
use crate::ast::{Literal, Pattern};
use bpc_lexer::TokenKind;

impl Parser {
    pub(crate) fn parse_pattern(&mut self) -> ParseResult<Pattern> {
        self.nested(Self::parse_pattern_inner)
    }

    fn parse_pattern_inner(&mut self) -> ParseResult<Pattern> {
        match self.kind() {
            TokenKind::Identifier | TokenKind::KwSelf => self.parse_path_or_binding(),
            TokenKind::Minus => {
                self.advance();
                let token = self.expect(TokenKind::IntLiteral, "expected integer after -")?;
                Ok(Pattern::Literal(Literal::Int(format!(
                    "-{}",
                    self.text(token)
                ))))
            }
            TokenKind::IntLiteral => Ok(Pattern::Literal(Literal::Int(self.take_text()))),
            TokenKind::FloatLiteral => Ok(Pattern::Literal(Literal::Float(self.take_text()))),
            TokenKind::StringLiteral => Ok(Pattern::Literal(Literal::String(self.take_text()))),
            TokenKind::CharLiteral => Ok(Pattern::Literal(Literal::Char(self.take_text()))),
            TokenKind::KwTrue => {
                self.advance();
                Ok(Pattern::Literal(Literal::Bool(true)))
            }
            TokenKind::KwFalse => {
                self.advance();
                Ok(Pattern::Literal(Literal::Bool(false)))
            }
            TokenKind::KwNull => {
                self.advance();
                Ok(Pattern::Literal(Literal::Null))
            }
            other => {
                let token = self.peek();
                self.error_at(
                    token,
                    format!("expected pattern, found {}", other.name()),
                    "patterns are _, names, literals or Enum.Variant",
                );
                Err(())
            }
        }
    }

    fn parse_path_or_binding(&mut self) -> ParseResult<Pattern> {
        let token = self.advance();
        let mut name = self.text(token).to_owned();
        self.parse_turbofish(&mut name)?;
        if !self.at(TokenKind::Dot) && !self.at(TokenKind::ColonColon) {
            if name == "_" {
                return Ok(Pattern::Wildcard);
            }
            return Ok(Pattern::Identifier(name));
        }
        let mut segments = vec![name];
        while self.at(TokenKind::Dot) || self.at(TokenKind::ColonColon) {
            self.advance();
            let (segment, _) = self.expect_name("expected path segment")?;
            segments.push(segment);
        }
        if self.eat(TokenKind::LParen).is_none() {
            return Ok(Pattern::Path(segments));
        }
        let mut fields = Vec::new();
        while !self.at(TokenKind::RParen) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RParen, "unterminated payload pattern")?;
            }
            fields.push(self.parse_pattern()?);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect(TokenKind::RParen, "expected ) after payload pattern")?;
        Ok(Pattern::Variant {
            path: segments,
            fields,
        })
    }

    pub(crate) fn take_text(&mut self) -> String {
        let token = self.advance();
        self.text(token).to_owned()
    }
}
