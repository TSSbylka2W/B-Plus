use super::{ParseResult, Parser};
use crate::ast::ImportItem;
use bpc_lexer::TokenKind;

impl Parser {
    pub(crate) fn parse_import(&mut self) -> ParseResult<ImportItem> {
        self.expect(TokenKind::KwImport, "expected import")?;
        let token = self.expect(
            TokenKind::StringLiteral,
            "import needs a quoted path, for example import \"lib.bplus\"",
        )?;
        let text = self.text(token);
        let path = text
            .strip_prefix('"')
            .and_then(|inner| inner.strip_suffix('"'))
            .unwrap_or(text)
            .to_owned();
        let _ = self.eat(TokenKind::Semicolon);
        Ok(ImportItem { path })
    }
}
