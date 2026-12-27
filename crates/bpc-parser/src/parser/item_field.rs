use super::{ParseResult, Parser};
use crate::ast::{Attribute, FieldDef, StructItem};
use bpc_lexer::TokenKind;

impl Parser {
    pub(super) fn parse_field_item(&mut self) -> ParseResult<StructItem> {
        self.advance();
        let (name, _) = self.expect_name("field view needs a name")?;
        self.expect(TokenKind::Colon, "expected : after field view name")?;
        let base_start = self.peek().start();
        let (base, base_span) = self.expect_name("expected Bytes<N> after :")?;
        if base != "Bytes" {
            self.error(
                base_span,
                "field view must be declared over Bytes<N>".to_owned(),
                "write `field Header : Bytes<16> { ... }`",
            );
            return Err(());
        }
        self.expect(TokenKind::Less, "expected < after Bytes")?;
        let size = self.parse_byte_count("expected byte count after Bytes<")?;
        self.expect(TokenKind::Greater, "expected > after Bytes size")?;
        let bytes_span = self.span(base_start);
        self.expect(TokenKind::LBrace, "expected { after Bytes<N>")?;
        let mut fields = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated field view body")?;
            }
            let field_start = self.peek().start();
            let attributes = self.parse_attributes()?;
            let (field_name, _) = self.expect_name("field needs a name")?;
            self.expect(TokenKind::Colon, "expected : after field name")?;
            let ty = self.parse_type()?;
            let offset = if self.eat(TokenKind::At).is_some() {
                self.parse_byte_count("expected byte offset after @")?
            } else if self.at_ident_word("at") {
                self.advance();
                if !self.at_ident_word("byte") {
                    let span = self.peek().span();
                    self.error(
                        span,
                        "expected `byte` after `at` in field offset".to_owned(),
                        "write `value: u32 at byte 0`",
                    );
                    return Err(());
                }
                self.advance();
                self.parse_byte_count("expected byte offset after `at byte`")?
            } else {
                let span = self.peek().span();
                self.error(
                    span,
                    "expected @ offset or `at byte` offset after field type".to_owned(),
                    "write `value: u32 @ 0` or `value: u32 at byte 0`",
                );
                return Err(());
            };
            fields.push(FieldDef {
                name: field_name,
                ty,
                attributes,
                span: self.span(field_start),
                offset: Some(offset),
            });
            let _ = self.eat(TokenKind::Comma);
            let _ = self.eat(TokenKind::Semicolon);
        }
        self.expect(TokenKind::RBrace, "expected } after field view fields")?;
        Ok(StructItem {
            name,
            type_params: Vec::new(),
            const_params: Vec::new(),
            is_view: true,
            attributes: vec![Attribute {
                name: "field".to_owned(),
                arg: Some(size.to_string()),
                span: bytes_span,
            }],
            fields,
        })
    }

    fn parse_byte_count(&mut self, help: &str) -> ParseResult<u64> {
        let token = self.expect(TokenKind::IntLiteral, help)?;
        let raw = self.text(token).to_owned();
        let Some(value) = super::ty_range::parse_bound_number(&raw) else {
            self.error_at(
                token,
                format!("invalid integer `{raw}`"),
                "use a decimal, hex, binary, or octal integer literal",
            );
            return Err(());
        };
        let Ok(value) = u64::try_from(value) else {
            self.error_at(
                token,
                "byte count is too large".to_owned(),
                "use a value that fits in 64 bits",
            );
            return Err(());
        };
        Ok(value)
    }
}
