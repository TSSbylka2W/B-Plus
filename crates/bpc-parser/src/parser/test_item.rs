use super::{ParseResult, Parser};
use crate::ast::{Param, TestItem};
use bpc_lexer::TokenKind;

impl Parser {
    pub(crate) fn parse_test(&mut self) -> ParseResult<TestItem> {
        self.expect(TokenKind::Identifier, "expected test")?;
        let token = self.expect(
            TokenKind::StringLiteral,
            "test needs a quoted name, for example test \"adds\" { ... }",
        )?;
        let raw = self.text(token);
        let name = raw
            .strip_prefix('"')
            .and_then(|inner| inner.strip_suffix('"'))
            .unwrap_or(raw)
            .to_owned();
        let provided = if self.at(TokenKind::Identifier) && self.text(self.peek()) == "provide" {
            let start = self.advance().start();
            self.parse_provider_names(start, "provide")?
        } else {
            Vec::new()
        };
        let properties = if self.at_ident_word("property") {
            self.advance();
            self.parse_property_params()?
        } else {
            Vec::new()
        };
        let body = self.parse_block()?;
        Ok(TestItem {
            name,
            body,
            provided,
            properties,
        })
    }

    fn parse_property_params(&mut self) -> ParseResult<Vec<Param>> {
        let mut params = Vec::new();
        loop {
            if self.at(TokenKind::LBrace) {
                break;
            }
            let (param_name, _) = self.expect_name("property parameter needs a name")?;
            self.expect(TokenKind::Colon, "expected : after property parameter name")?;
            let ty = self.parse_type()?;
            params.push(Param {
                name: param_name,
                ty,
            });
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        if params.is_empty() {
            let span = self.peek().span();
            self.error(
                span,
                "property test needs at least one parameter".to_owned(),
                "write `property value: i64[0..16]` before the test block",
            );
            return Err(());
        }
        Ok(params)
    }
}
