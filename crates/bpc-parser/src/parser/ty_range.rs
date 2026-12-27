use super::{ParseResult, Parser};
use crate::ast::{ConstExpr, TypeExpr, valid_range_bounds};
use bpc_lexer::TokenKind;

impl Parser {
    pub(super) fn parse_range_suffix(&mut self, base: String) -> ParseResult<TypeExpr> {
        let bracket = self.expect(TokenKind::LBracket, "expected [ to start static range")?;
        let lo = self.parse_const_expr()?;
        self.expect(TokenKind::DotDot, "expected .. between static range bounds")?;
        let hi = self.parse_const_expr()?;
        self.expect(TokenKind::RBracket, "expected ] after static range")?;
        if !valid_range_bounds(&base, &lo, &hi) {
            self.error_code(
                "E0444",
                self.span(bracket.start()),
                format!(
                    "invalid static range `{base}[{}..{}]`",
                    lo.render(),
                    hi.render()
                ),
                "use an integer base type and bounds within that type with lo < hi",
            );
            return Err(());
        }
        Ok(TypeExpr::Range { base, lo, hi })
    }

    pub(super) fn parse_range_from_to(&mut self, base: String) -> ParseResult<TypeExpr> {
        let start = self.peek().start();
        self.expect_ident_word("from")?;
        let lo = self.parse_const_expr()?;
        if !self.at_ident_word("to") {
            let span = self.peek().span();
            self.error(
                span,
                "expected `to` between static range bounds".to_owned(),
                "write `i64[0..N]` or `i64 from 0 to N`",
            );
            return Err(());
        }
        self.advance();
        let hi = self.parse_const_expr()?;
        if !valid_range_bounds(&base, &lo, &hi) {
            self.error_code(
                "E0444",
                self.span(start),
                format!(
                    "invalid static range `{base}[{}..{}]`",
                    lo.render(),
                    hi.render()
                ),
                "use an integer base type and bounds within that type with lo < hi",
            );
            return Err(());
        }
        Ok(TypeExpr::Range { base, lo, hi })
    }

    pub(super) fn parse_bounded_bytes_type(&mut self) -> ParseResult<TypeExpr> {
        let start = self.peek().start();
        self.expect(TokenKind::Less, "expected < after Bytes")?;
        let min_token = self.expect(
            TokenKind::IntLiteral,
            "expected minimum length after Bytes<",
        )?;
        let min =
            parse_bound_number(self.text(min_token)).and_then(|value| u64::try_from(value).ok());
        let max = if self.at(TokenKind::Greater) {
            min
        } else {
            self.expect(TokenKind::DotDot, "expected .. after minimum slice length")?;
            if self.at(TokenKind::Greater) {
                None
            } else {
                let max_token =
                    self.expect(TokenKind::IntLiteral, "expected maximum slice length")?;
                let parsed = parse_bound_number(self.text(max_token))
                    .and_then(|value| u64::try_from(value).ok());
                if parsed.is_none() {
                    self.error_code(
                        "E0444",
                        self.span(start),
                        "invalid maximum slice length".to_owned(),
                        "use a non-negative integer that fits in 64 bits",
                    );
                    return Err(());
                }
                parsed
            }
        };
        self.expect(TokenKind::Greater, "expected > after bounded slice type")?;
        let valid = min.is_some_and(|min| min > 0 && max.is_none_or(|max| max >= min));
        if !valid {
            self.error_code(
                "E0444",
                self.span(start),
                "invalid bounded slice bounds".to_owned(),
                "write `Bytes<min..>` or `Bytes<min..max>` with 1 <= min <= max",
            );
            return Err(());
        }
        let Some(min) = min else {
            return Err(());
        };
        Ok(TypeExpr::bounded_bytes(min, max))
    }

    pub(super) fn parse_const_expr(&mut self) -> ParseResult<ConstExpr> {
        let start = self.peek().start();
        let first = self.parse_const_atom()?;
        if !matches!(self.kind(), TokenKind::Plus | TokenKind::Minus) {
            return Ok(first);
        }
        let add = self.kind() == TokenKind::Plus;
        self.advance();
        let second = self.parse_const_atom()?;
        if matches!(self.kind(), TokenKind::Plus | TokenKind::Minus) {
            self.error_code(
                "E0444",
                self.span(start),
                "too many arithmetic operations in const expression".to_owned(),
                "write a single `N + C` or `N - C` expression",
            );
            return Err(());
        }
        let Some(combined) = ConstExpr::combine(first, second, add) else {
            self.error_code(
                "E0444",
                self.span(start),
                "const expression overflows i128".to_owned(),
                "use smaller integer constants",
            );
            return Err(());
        };
        Ok(combined)
    }

    pub(crate) fn parse_const_param(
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

    fn parse_const_atom(&mut self) -> ParseResult<ConstExpr> {
        let negative = self.eat(TokenKind::Minus).is_some();
        let token = self.peek();
        if token.kind() == TokenKind::Identifier {
            self.advance();
            let name = self.text(token).to_owned();
            return Ok(ConstExpr::Param { negative, name });
        }
        if token.kind() != TokenKind::IntLiteral {
            self.error_code(
                "E0444",
                token.span(),
                format!(
                    "expected integer or const parameter in const expression, found {}",
                    token.kind().name()
                ),
                "write a static range such as i64[0..100] or i64[0..N - 1]",
            );
            return Err(());
        }
        self.advance();
        let raw = self.text(token);
        let Some(magnitude) = parse_bound_number(raw) else {
            self.error_code(
                "E0444",
                token.span(),
                format!("invalid integer in const expression `{raw}`"),
                "write a decimal, hex, binary, or octal integer literal",
            );
            return Err(());
        };
        Ok(ConstExpr::Const(if negative {
            magnitude.saturating_neg()
        } else {
            magnitude
        }))
    }
}

pub(super) fn parse_bound_number(raw: &str) -> Option<i128> {
    let clean = raw.replace('_', "");
    let (radix, digits) = clean
        .strip_prefix("0x")
        .or_else(|| clean.strip_prefix("0X"))
        .map_or_else(
            || {
                clean
                    .strip_prefix("0b")
                    .or_else(|| clean.strip_prefix("0B"))
                    .map_or_else(
                        || {
                            clean
                                .strip_prefix("0o")
                                .or_else(|| clean.strip_prefix("0O"))
                                .map_or((10, clean.as_str()), |rest| (8, rest))
                        },
                        |rest| (2, rest),
                    )
            },
            |rest| (16, rest),
        );
    i128::from_str_radix(digits, radix).ok()
}
