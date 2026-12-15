use super::{ParseResult, Parser};
use crate::ast::TypeExpr;
use bpc_lexer::TokenKind;

const TYPE_KEYWORDS: &[TokenKind] = &[
    TokenKind::KwI8,
    TokenKind::KwI16,
    TokenKind::KwI32,
    TokenKind::KwI64,
    TokenKind::KwU8,
    TokenKind::KwU16,
    TokenKind::KwU32,
    TokenKind::KwU64,
    TokenKind::KwF32,
    TokenKind::KwF64,
    TokenKind::KwBool,
    TokenKind::KwString,
    TokenKind::KwVoid,
    TokenKind::KwAny,
];

impl Parser {
    pub(crate) fn parse_type(&mut self) -> ParseResult<TypeExpr> {
        match self.kind() {
            TokenKind::LBracket => self.parse_array_type(),
            TokenKind::Amp => {
                self.advance();
                let _ = self.eat(TokenKind::KwMut);
                Ok(TypeExpr::Reference(Box::new(self.parse_type()?)))
            }
            TokenKind::KwRef => {
                self.advance();
                let mutable = self.eat(TokenKind::KwMut).is_some();
                let inner = Box::new(self.parse_type()?);
                if mutable {
                    Ok(TypeExpr::MutableReference(inner))
                } else {
                    Ok(TypeExpr::Reference(inner))
                }
            }
            kind if kind == TokenKind::Identifier || TYPE_KEYWORDS.contains(&kind) => {
                let token = self.advance();
                let name = self.text(token).to_owned();
                self.finish_named_type(name)
            }
            _ => {
                let token = self.peek();
                self.error_at(
                    token,
                    format!("expected type, found {}", token.kind().name()),
                    "write a type such as i64 or [4]i64",
                );
                Err(())
            }
        }
    }

    fn finish_named_type(&mut self, mut name: String) -> ParseResult<TypeExpr> {
        while self.eat(TokenKind::ColonColon).is_some() {
            let (segment, _) = self.expect_name("expected type name after ::")?;
            name.push_str("::");
            name.push_str(&segment);
        }
        Ok(TypeExpr::Named(name))
    }

    fn parse_array_type(&mut self) -> ParseResult<TypeExpr> {
        self.expect(TokenKind::LBracket, "expected [ to start array type")?;
        let length = if self.at(TokenKind::IntLiteral) {
            let token = self.advance();
            let parsed = self.text(token).replace('_', "").parse::<u64>().ok();
            if parsed.is_none() {
                self.error_at(
                    token,
                    "invalid array length".to_owned(),
                    "use a non-negative integer literal",
                );
                return Err(());
            }
            parsed
        } else {
            None
        };
        self.expect(TokenKind::RBracket, "expected ] after array length")?;
        let element = Box::new(self.parse_type()?);
        Ok(TypeExpr::Array { length, element })
    }
}
