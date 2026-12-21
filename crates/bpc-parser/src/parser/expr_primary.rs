use super::names::{can_start_expr, is_name_keyword};
use super::{ParseResult, Parser};
use crate::ast::{Expr, ExprKind, FieldInit, Literal, MatchArm, SizeofOperand};
use bpc_lexer::TokenKind;

impl Parser {
    pub(crate) fn parse_primary(&mut self) -> ParseResult<Expr> {
        let token = self.peek();
        let start = token.start();
        match token.kind() {
            TokenKind::IntLiteral
            | TokenKind::FloatLiteral
            | TokenKind::StringLiteral
            | TokenKind::CharLiteral
            | TokenKind::ByteLiteral
            | TokenKind::ByteStringLiteral => Ok(self.parse_literal()),
            TokenKind::KwTrue => {
                self.advance();
                Ok(Expr::new(
                    ExprKind::Literal(Literal::Bool(true)),
                    self.span(start),
                ))
            }
            TokenKind::KwFalse => {
                self.advance();
                Ok(Expr::new(
                    ExprKind::Literal(Literal::Bool(false)),
                    self.span(start),
                ))
            }
            TokenKind::KwNull => {
                self.advance();
                Ok(Expr::new(
                    ExprKind::Literal(Literal::Null),
                    self.span(start),
                ))
            }
            TokenKind::KwSizeof => self.parse_sizeof(false),
            TokenKind::KwAlignof => self.parse_sizeof(true),
            TokenKind::Identifier
                if self.text(token) == "move"
                    && matches!(self.kind_at(1), TokenKind::Pipe | TokenKind::PipePipe) =>
            {
                self.parse_closure()
            }
            TokenKind::Identifier
                if self.text(token) == "asm" && self.kind_at(1) == TokenKind::Bang =>
            {
                self.parse_asm_macro()
            }
            TokenKind::Identifier | TokenKind::KwSelf => self.parse_name_expression(),
            kind if is_name_keyword(kind) => self.parse_name_expression(),
            TokenKind::LParen => self.parse_parenthesized(),
            TokenKind::LBracket => self.parse_array_literal(),
            TokenKind::LBrace => {
                let block = self.parse_block()?;
                Ok(Expr::new(ExprKind::Block(block), self.span(start)))
            }
            TokenKind::Pipe | TokenKind::PipePipe => self.parse_closure(),
            TokenKind::KwIf => self.parse_if_expression(),
            TokenKind::KwMatch => self.parse_match_expression(),
            TokenKind::KwWhen => self.parse_when_expression(),
            TokenKind::KwReturn => {
                self.advance();
                let value = if can_start_expr(self.kind()) {
                    Some(Box::new(self.parse_expr()?))
                } else {
                    None
                };
                Ok(Expr::new(ExprKind::Return(value), self.span(start)))
            }
            TokenKind::KwBreak => {
                self.advance();
                Ok(Expr::new(ExprKind::Break, self.span(start)))
            }
            TokenKind::KwContinue => {
                self.advance();
                Ok(Expr::new(ExprKind::Continue, self.span(start)))
            }
            _ => {
                self.error_at(
                    token,
                    format!("expected expression, found {}", token.kind().name()),
                    "write a literal, name, call or parenthesized expression",
                );
                Err(())
            }
        }
    }

    fn parse_sizeof(&mut self, alignment: bool) -> ParseResult<Expr> {
        let keyword = self.advance();
        self.expect(TokenKind::LParen, "expected ( after sizeof/alignof")?;
        let operand = if self.starts_unambiguous_type() {
            SizeofOperand::Type(self.parse_type()?)
        } else {
            SizeofOperand::Expr(Box::new(self.with_struct_literal(true, Self::parse_expr)?))
        };
        self.expect(TokenKind::RParen, "expected ) after sizeof/alignof operand")?;
        let kind = if alignment {
            ExprKind::Alignof(operand)
        } else {
            ExprKind::Sizeof(operand)
        };
        Ok(Expr::new(kind, self.span(keyword.start())))
    }

    fn starts_unambiguous_type(&self) -> bool {
        matches!(
            self.kind(),
            TokenKind::KwI8
                | TokenKind::KwI16
                | TokenKind::KwI32
                | TokenKind::KwI64
                | TokenKind::KwU8
                | TokenKind::KwU16
                | TokenKind::KwU32
                | TokenKind::KwU64
                | TokenKind::KwF32
                | TokenKind::KwF64
                | TokenKind::KwBool
                | TokenKind::KwString
                | TokenKind::KwVoid
                | TokenKind::KwAny
                | TokenKind::LBracket
        )
    }

    fn parse_literal(&mut self) -> Expr {
        let token = self.advance();
        let text = self.text(token).to_owned();
        let literal = match token.kind() {
            TokenKind::IntLiteral => Literal::Int(text),
            TokenKind::FloatLiteral => Literal::Float(text),
            TokenKind::StringLiteral => Literal::String(text),
            TokenKind::CharLiteral => Literal::Char(text),
            TokenKind::ByteLiteral => Literal::Byte(text),
            _ => Literal::ByteString(text),
        };
        Expr::new(ExprKind::Literal(literal), token.span())
    }

    fn parse_name_expression(&mut self) -> ParseResult<Expr> {
        let (mut name, span) = if self.at(TokenKind::KwSelf) {
            let token = self.advance();
            ("Self".to_owned(), token.span())
        } else if self.at(TokenKind::Identifier) || is_name_keyword(self.kind()) {
            let token = self.advance();
            (self.text(token).to_owned(), token.span())
        } else {
            self.expect_name("expected name")?
        };
        self.parse_turbofish(&mut name)?;
        let start = span.start();
        if name == "Self" || self.kind() != TokenKind::LBrace || !self.allow_struct_literal {
            return Ok(Expr::new(ExprKind::Identifier(name), span));
        }
        self.parse_struct_literal(name, start)
    }

    fn parse_struct_literal(&mut self, name: String, start: u32) -> ParseResult<Expr> {
        self.expect(TokenKind::LBrace, "expected { in struct literal")?;
        let mut fields = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated struct literal")?;
            }
            let (field_name, _) = self.expect_name("field needs a name")?;
            let value = if self.eat(TokenKind::Colon).is_some() {
                self.parse_expr()?
            } else {
                Expr::new(ExprKind::Identifier(field_name.clone()), self.peek().span())
            };
            fields.push(FieldInit {
                name: field_name,
                value,
            });
            let _ = self.eat(TokenKind::Comma);
            let _ = self.eat(TokenKind::Semicolon);
        }
        self.expect(TokenKind::RBrace, "expected } after struct literal")?;
        Ok(Expr::new(
            ExprKind::StructLiteral { name, fields },
            self.span(start),
        ))
    }

    fn parse_parenthesized(&mut self) -> ParseResult<Expr> {
        let open = self.expect(TokenKind::LParen, "expected (")?;
        let inner = self.with_struct_literal(true, Self::parse_expr)?;
        self.expect(TokenKind::RParen, "expected )")?;
        Ok(Expr::new(
            ExprKind::Paren(Box::new(inner)),
            self.span(open.start()),
        ))
    }

    fn parse_array_literal(&mut self) -> ParseResult<Expr> {
        let open = self.expect(TokenKind::LBracket, "expected [")?;
        if self.eat(TokenKind::RBracket).is_some() {
            return Ok(Expr::new(
                ExprKind::Array(Vec::new()),
                self.span(open.start()),
            ));
        }
        let first = self.with_struct_literal(true, Self::parse_expr)?;
        if self.eat(TokenKind::Semicolon).is_some() {
            let count_token = self.peek();
            let count = if count_token.kind() == TokenKind::IntLiteral {
                let token = self.advance();
                let text = self.text(token).replace('_', "");
                text.parse::<u64>().ok()
            } else {
                None
            };
            let Some(count) = count else {
                self.error_at(
                    count_token,
                    "expected integer length in `[value; N]`".to_owned(),
                    "use a non-negative integer literal after `;`",
                );
                return Err(());
            };
            self.expect(TokenKind::RBracket, "expected ] after array repeat")?;
            return Ok(Expr::new(
                ExprKind::ArrayRepeat {
                    element: Box::new(first),
                    count,
                },
                self.span(open.start()),
            ));
        }
        let mut elements = vec![first];
        while self.eat(TokenKind::Comma).is_some() {
            if self.at(TokenKind::RBracket) {
                break;
            }
            elements.push(self.with_struct_literal(true, Self::parse_expr)?);
        }
        self.expect(TokenKind::RBracket, "expected ] after array literal")?;
        Ok(Expr::new(
            ExprKind::Array(elements),
            self.span(open.start()),
        ))
    }

    fn parse_if_expression(&mut self) -> ParseResult<Expr> {
        self.nested(Self::parse_if_expression_inner)
    }

    fn parse_if_expression_inner(&mut self) -> ParseResult<Expr> {
        let keyword = self.expect(TokenKind::KwIf, "expected if")?;
        let condition = self.with_struct_literal(false, Self::parse_expr)?;
        let then_branch = self.parse_block()?;
        let else_branch = if self.eat(TokenKind::KwElse).is_some() {
            if self.at(TokenKind::KwIf) {
                Some(Box::new(self.parse_if_expression()?))
            } else {
                let block = self.parse_block()?;
                let span = block.span;
                Some(Box::new(Expr::new(ExprKind::Block(block), span)))
            }
        } else {
            None
        };
        Ok(Expr::new(
            ExprKind::If {
                condition: Box::new(condition),
                then_branch,
                else_branch,
            },
            self.span(keyword.start()),
        ))
    }

    fn parse_match_expression(&mut self) -> ParseResult<Expr> {
        let keyword = self.expect(TokenKind::KwMatch, "expected match")?;
        let scrutinee = self.with_struct_literal(false, Self::parse_expr)?;
        self.expect(TokenKind::LBrace, "expected { after match scrutinee")?;
        let mut arms = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated match")?;
            }
            let arm_start = self.peek().start();
            let pattern = self.parse_pattern()?;
            let guard = if self.eat(TokenKind::KwIf).is_some() {
                Some(self.with_struct_literal(false, Self::parse_expr)?)
            } else {
                None
            };
            self.expect(TokenKind::FatArrow, "expected => after pattern")?;
            let body = self.parse_expr()?;
            arms.push(MatchArm {
                pattern,
                guard,
                body,
                span: self.span(arm_start),
            });
            let _ = self.eat(TokenKind::Comma);
        }
        self.expect(TokenKind::RBrace, "expected } after match arms")?;
        Ok(Expr::new(
            ExprKind::Match {
                scrutinee: Box::new(scrutinee),
                arms,
            },
            self.span(keyword.start()),
        ))
    }
}
