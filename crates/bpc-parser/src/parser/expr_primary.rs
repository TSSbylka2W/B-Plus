use super::{ParseResult, Parser};
use crate::ast::{Expr, ExprKind, FieldInit, Literal, MatchArm, SizeofOperand};
use bpc_lexer::TokenKind;

const NAME_KEYWORDS: &[TokenKind] = &[
    TokenKind::KwPrint,
    TokenKind::KwRun,
    TokenKind::KwFree,
    TokenKind::KwBody,
    TokenKind::KwStep,
    TokenKind::KwPublish,
    TokenKind::KwEnter,
    TokenKind::KwExit,
    TokenKind::KwPanic,
    TokenKind::KwSizeof,
    TokenKind::KwAlignof,
    TokenKind::KwTypeof,
    TokenKind::KwThis,
    TokenKind::KwSuper,
    TokenKind::KwMachine,
    TokenKind::KwKernel,
    TokenKind::KwType,
];

fn is_name_keyword(kind: TokenKind) -> bool {
    NAME_KEYWORDS.contains(&kind)
}

pub(super) fn can_start_expr(kind: TokenKind) -> bool {
    is_name_keyword(kind)
        || matches!(
            kind,
            TokenKind::IntLiteral
                | TokenKind::FloatLiteral
                | TokenKind::StringLiteral
                | TokenKind::CharLiteral
                | TokenKind::ByteLiteral
                | TokenKind::ByteStringLiteral
                | TokenKind::KwTrue
                | TokenKind::KwFalse
                | TokenKind::KwNull
                | TokenKind::Identifier
                | TokenKind::KwSelf
                | TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::KwIf
                | TokenKind::KwMatch
                | TokenKind::KwReturn
                | TokenKind::KwBreak
                | TokenKind::KwContinue
                | TokenKind::Minus
                | TokenKind::Bang
                | TokenKind::Tilde
                | TokenKind::Amp
                | TokenKind::Star
                | TokenKind::KwNot
                | TokenKind::KwRef
                | TokenKind::KwDeref
                | TokenKind::KwTry
        )
}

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
            TokenKind::Identifier | TokenKind::KwSelf => self.parse_name_expression(),
            kind if is_name_keyword(kind) => self.parse_name_expression(),
            TokenKind::LParen => self.parse_parenthesized(),
            TokenKind::LBracket => self.parse_array_literal(),
            TokenKind::LBrace => {
                let block = self.parse_block()?;
                Ok(Expr::new(ExprKind::Block(block), self.span(start)))
            }
            TokenKind::KwIf => self.parse_if_expression(),
            TokenKind::KwMatch => self.parse_match_expression(),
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
        let (name, span) = if self.at(TokenKind::KwSelf) {
            let token = self.advance();
            ("Self".to_owned(), token.span())
        } else if self.at(TokenKind::Identifier) || is_name_keyword(self.kind()) {
            let token = self.advance();
            (self.text(token).to_owned(), token.span())
        } else {
            self.expect_name("expected name")?
        };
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
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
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
        let mut elements = Vec::new();
        while !self.at(TokenKind::RBracket) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBracket, "unterminated array literal")?;
            }
            elements.push(self.parse_expr()?);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect(TokenKind::RBracket, "expected ] after array literal")?;
        Ok(Expr::new(
            ExprKind::Array(elements),
            self.span(open.start()),
        ))
    }

    fn parse_if_expression(&mut self) -> ParseResult<Expr> {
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
