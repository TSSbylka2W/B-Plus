use super::{ParseResult, Parser};
use crate::ast::Attribute;
use bpc_lexer::TokenKind;

impl Parser {
    pub(crate) fn parse_attributes(&mut self) -> ParseResult<Vec<Attribute>> {
        let mut attributes = Vec::new();
        while self.at(TokenKind::Hash) {
            let start = self.advance().start();
            self.expect(TokenKind::LBracket, "expected [ after #")?;
            let (name, _) = self.expect_name("attribute needs a name")?;
            let arg = if self.eat(TokenKind::LParen).is_some() {
                let token = self.peek();
                let value = match token.kind() {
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
                self.expect(TokenKind::RParen, "expected ) after attribute argument")?;
                Some(value)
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
}
