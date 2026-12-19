use super::{ParseResult, Parser};
use crate::ast::TestItem;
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
        let body = self.parse_block()?;
        Ok(TestItem { name, body })
    }
}
