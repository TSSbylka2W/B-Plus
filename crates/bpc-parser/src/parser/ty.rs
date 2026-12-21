use super::{ParseResult, Parser};
use crate::ast::{TraitBound, TypeExpr};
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
        self.nested(Self::parse_type_inner)
    }

    fn parse_type_inner(&mut self) -> ParseResult<TypeExpr> {
        match self.kind() {
            TokenKind::KwFn => self.parse_function_type(),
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
            TokenKind::Identifier
                if self.text(self.peek()) == "view" && self.kind_at(1) == TokenKind::Identifier =>
            {
                self.advance();
                let inner = Box::new(self.parse_type()?);
                Ok(TypeExpr::Pointer(inner))
            }
            TokenKind::KwSelf => {
                self.advance();
                Ok(TypeExpr::Named("Self".to_owned()))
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
        if name == "Bytes" && self.at(TokenKind::Less) {
            return self.parse_bounded_bytes_type();
        }
        if self.at(TokenKind::Less) {
            let args = self.parse_generic_args()?;
            name.push('<');
            name.push_str(&args.join(","));
            name.push('>');
        }
        if self.at(TokenKind::LBracket) {
            return self.parse_range_suffix(name);
        }
        Ok(TypeExpr::Named(name))
    }

    pub(crate) fn parse_type_params(&mut self) -> ParseResult<(Vec<String>, Vec<String>)> {
        let mut params = Vec::new();
        let mut const_params = Vec::new();
        if self.eat(TokenKind::Less).is_none() {
            return Ok((params, const_params));
        }
        while !self.at(TokenKind::Greater) {
            if self.at(TokenKind::KwConst) {
                self.parse_const_param(&mut params, &mut const_params)?;
            } else {
                let (name, _) = self.expect_name("type parameter needs a name")?;
                params.push(name);
            }
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect_greater("expected > after type parameters")?;
        Ok((params, const_params))
    }

    pub(crate) fn parse_bounded_type_params(
        &mut self,
    ) -> ParseResult<(Vec<String>, Vec<String>, Vec<TraitBound>)> {
        let mut params = Vec::new();
        let mut const_params = Vec::new();
        let mut bounds = Vec::new();
        if self.eat(TokenKind::Less).is_none() {
            return Ok((params, const_params, bounds));
        }
        while !self.at(TokenKind::Greater) {
            if self.at(TokenKind::KwConst) {
                self.parse_const_param(&mut params, &mut const_params)?;
            } else {
                let (name, _) = self.expect_name("type parameter needs a name")?;
                params.push(name.clone());
                if self.eat(TokenKind::Colon).is_some() {
                    loop {
                        let (trait_name, span) =
                            self.expect_name("trait bound needs a trait name")?;
                        bounds.push(TraitBound {
                            ty: name.clone(),
                            trait_name,
                            span,
                        });
                        if self.eat(TokenKind::Plus).is_none() {
                            break;
                        }
                    }
                }
            }
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect_greater("expected > after type parameters")?;
        Ok((params, const_params, bounds))
    }

    fn parse_const_param(
        &mut self,
        params: &mut Vec<String>,
        const_params: &mut Vec<String>,
    ) -> ParseResult<()> {
        self.expect(TokenKind::KwConst, "expected const")?;
        let (name, _) = self.expect_name("const parameter needs a name")?;
        self.expect(TokenKind::Colon, "expected : after const parameter name")?;
        let start = self.peek().start();
        let ty = self.parse_type()?;
        let rendered = ty.render();
        if rendered != "i64" && rendered != "u64" {
            self.error(
                self.span(start),
                "const parameter must have type i64 or u64".to_owned(),
                "write `const N: i64` or `const N: u64`",
            );
            return Err(());
        }
        params.push(name.clone());
        const_params.push(name);
        Ok(())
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
            if self.at(TokenKind::IntLiteral) {
                let token = self.advance();
                args.push(self.text(token).replace('_', ""));
            } else {
                let ty = self.parse_type()?;
                args.push(ty.render());
            }
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect_greater("expected > after type arguments")?;
        Ok(args)
    }

    fn parse_function_type(&mut self) -> ParseResult<TypeExpr> {
        self.expect(TokenKind::KwFn, "expected fn in function type")?;
        self.expect(TokenKind::LParen, "expected ( after fn")?;
        let mut params = Vec::new();
        while !self.at(TokenKind::RParen) {
            params.push(self.parse_type()?);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect(
            TokenKind::RParen,
            "expected ) after function type parameters",
        )?;
        let ret = if self.eat(TokenKind::Arrow).is_some() {
            self.parse_type()?
        } else {
            TypeExpr::Named("void".to_owned())
        };
        Ok(TypeExpr::Function {
            params,
            ret: Box::new(ret),
        })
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
        let length = if matches!(
            self.kind(),
            TokenKind::IntLiteral | TokenKind::Identifier | TokenKind::Minus
        ) {
            let start = self.peek().start();
            let expr = self.parse_const_expr()?;
            if let Some(value) = expr.as_const() {
                if value < 0 || u64::try_from(value).is_err() {
                    self.error_code(
                        "E0444",
                        self.span(start),
                        "invalid array length".to_owned(),
                        "use a non-negative integer or const parameter",
                    );
                    return Err(());
                }
                Some(value.to_string())
            } else {
                Some(expr.render())
            }
        } else {
            None
        };
        self.expect(TokenKind::RBracket, "expected ] after array length")?;
        let element = Box::new(self.parse_type()?);
        Ok(TypeExpr::Array { length, element })
    }
}
