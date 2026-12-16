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
            TokenKind::Star => {
                self.advance();
                let inner = Box::new(self.parse_type()?);
                Ok(TypeExpr::Pointer(inner))
            }
            TokenKind::Amp | TokenKind::KwRef => {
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
        if self.at(TokenKind::Less) {
            let args = self.parse_generic_args()?;
            name.push('<');
            name.push_str(&args.join(","));
            name.push('>');
        }
        Ok(TypeExpr::Named(name))
    }

    pub(crate) fn parse_type_params(&mut self) -> ParseResult<Vec<String>> {
        let mut params = Vec::new();
        if self.eat(TokenKind::Less).is_none() {
            return Ok(params);
        }
        while !self.at(TokenKind::Greater) {
            let (name, _) = self.expect_name("type parameter needs a name")?;
            params.push(name);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect_greater("expected > after type parameters")?;
        Ok(params)
    }

    pub(crate) fn parse_turbofish(&mut self, name: &mut String) -> ParseResult<()> {
        if !(self.at(TokenKind::ColonColon) && self.kind_at(1) == TokenKind::Less) {
            return Ok(());
        }
        self.advance();
        self.advance();
        let args = self.parse_generic_list()?;
        name.push_str("::<");
        name.push_str(&args.join(","));
        name.push('>');
        Ok(())
    }

    fn parse_generic_args(&mut self) -> ParseResult<Vec<String>> {
        self.expect(TokenKind::Less, "expected < to start type arguments")?;
        self.parse_generic_list()
    }

    fn parse_generic_list(&mut self) -> ParseResult<Vec<String>> {
        let mut args = Vec::new();
        loop {
            let ty = self.parse_type()?;
            args.push(ty.render());
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect_greater("expected > after type arguments")?;
        Ok(args)
    }

    fn expect_greater(&mut self, help: &str) -> ParseResult<()> {
        if self.at(TokenKind::Greater) {
            self.advance();
            return Ok(());
        }
        if self.at(TokenKind::Shr) {
            let token = self.peek();
            self.tokens[self.position] =
                bpc_lexer::Token::new(TokenKind::Greater, token.start() + 1, token.end());
            return Ok(());
        }
        self.expect(TokenKind::Greater, help)?;
        Ok(())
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
