use super::names::can_start_expr;
use super::{ParseResult, Parser};
use crate::ast::{AssignOp, BinaryOp, Expr, ExprKind, UnaryOp};
use bpc_lexer::TokenKind;

impl Parser {
    pub(crate) fn parse_expr(&mut self) -> ParseResult<Expr> {
        self.nested(Self::parse_assign)
    }

    fn parse_assign(&mut self) -> ParseResult<Expr> {
        self.nested(Self::parse_assign_inner)
    }

    fn parse_assign_inner(&mut self) -> ParseResult<Expr> {
        let start = self.peek().start();
        let target = self.parse_range()?;
        let Some(op) = assign_op(self.kind()) else {
            return Ok(target);
        };
        self.advance();
        let value = self.parse_assign()?;
        Ok(Expr::new(
            ExprKind::Assign {
                target: Box::new(target),
                op,
                value: Box::new(value),
            },
            self.span(start),
        ))
    }

    fn parse_range(&mut self) -> ParseResult<Expr> {
        let start = self.peek().start();
        if self.at_any(&[TokenKind::DotDot, TokenKind::DotDotEq]) {
            let inclusive = self.advance().kind() == TokenKind::DotDotEq;
            let end = if can_start_expr(self.kind()) {
                Some(Box::new(self.parse_binary(0)?))
            } else {
                None
            };
            return Ok(Expr::new(
                ExprKind::Range {
                    start: None,
                    end,
                    inclusive,
                },
                self.span(start),
            ));
        }
        let left = self.parse_binary(0)?;
        if !self.at_any(&[TokenKind::DotDot, TokenKind::DotDotEq]) {
            return Ok(left);
        }
        let inclusive = self.advance().kind() == TokenKind::DotDotEq;
        let end = if can_start_expr(self.kind()) {
            Some(Box::new(self.parse_binary(0)?))
        } else {
            None
        };
        Ok(Expr::new(
            ExprKind::Range {
                start: Some(Box::new(left)),
                end,
                inclusive,
            },
            self.span(start),
        ))
    }

    pub(crate) fn parse_range_bound(&mut self) -> ParseResult<Expr> {
        self.parse_binary(0)
    }

    fn parse_binary(&mut self, min_precedence: u8) -> ParseResult<Expr> {
        let start = self.peek().start();
        let mut left = self.parse_unary()?;
        loop {
            if self.at(TokenKind::TildeArrow) {
                if min_precedence > 0 {
                    break;
                }
                self.advance();
                let right = self.parse_binary(1)?;
                left = self.pipe_expr(left, right, start)?;
                continue;
            }
            let Some((op, precedence)) = binary_op(self.kind()) else {
                break;
            };
            if precedence < min_precedence {
                break;
            }
            self.advance();
            let right = self.parse_binary(precedence + 1)?;
            left = Expr::new(
                ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                self.span(start),
            );
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> ParseResult<Expr> {
        self.nested(Self::parse_unary_inner)
    }

    fn parse_unary_inner(&mut self) -> ParseResult<Expr> {
        let start = self.peek().start();
        let op = match self.kind() {
            TokenKind::Minus => Some(UnaryOp::Negate),
            TokenKind::Bang | TokenKind::KwNot => Some(UnaryOp::Not),
            TokenKind::Tilde => Some(UnaryOp::BitNot),
            TokenKind::Amp | TokenKind::KwRef => Some(UnaryOp::Reference),
            TokenKind::Star | TokenKind::KwDeref => Some(UnaryOp::Dereference),
            _ => None,
        };
        let Some(op) = op else {
            if self.eat(TokenKind::KwTry).is_some() {
                let operand = self.parse_unary()?;
                return Ok(Expr::new(
                    ExprKind::Try(Box::new(operand)),
                    self.span(start),
                ));
            }
            if self.eat(TokenKind::KwAwait).is_some() {
                if self.async_depth == 0 {
                    self.error(
                        self.span(start),
                        "`await` is only allowed inside an `async fn`".to_owned(),
                        "mark the enclosing function as `async fn`",
                    );
                    return Err(());
                }
                let operand = self.parse_unary()?;
                return Ok(Expr::new(operand.kind, self.span(start)));
            }
            return self.parse_postfix();
        };
        self.advance();
        let op = if matches!(op, UnaryOp::Reference) && self.eat(TokenKind::KwMut).is_some() {
            UnaryOp::MutableReference
        } else {
            op
        };
        let operand = self.parse_unary()?;
        Ok(Expr::new(
            ExprKind::Unary {
                op,
                operand: Box::new(operand),
            },
            self.span(start),
        ))
    }

    fn parse_postfix(&mut self) -> ParseResult<Expr> {
        let start = self.peek().start();
        let mut expression = self.parse_primary()?;
        loop {
            match self.kind() {
                TokenKind::LParen => {
                    self.advance();
                    let args = self.parse_arguments()?;
                    self.expect(TokenKind::RParen, "expected ) after arguments")?;
                    expression = Expr::new(
                        ExprKind::Call {
                            callee: Box::new(expression),
                            args,
                        },
                        self.span(start),
                    );
                }
                TokenKind::Dot => {
                    self.advance();
                    if self.eat(TokenKind::KwAwait).is_some() {
                        if self.async_depth == 0 {
                            self.error(
                                self.span(start),
                                "`await` is only allowed inside an `async fn`".to_owned(),
                                "mark the enclosing function as `async fn`",
                            );
                            return Err(());
                        }
                        expression = Expr::new(expression.kind, self.span(start));
                        continue;
                    }
                    let (name, _) = self.expect_name("expected member name after .")?;
                    expression = Expr::new(
                        ExprKind::Member {
                            object: Box::new(expression),
                            name,
                        },
                        self.span(start),
                    );
                }
                TokenKind::LBracket => {
                    self.advance();
                    let index = self.with_struct_literal(true, Self::parse_expr)?;
                    self.expect(TokenKind::RBracket, "expected ] after index")?;
                    expression = Expr::new(
                        ExprKind::Index {
                            object: Box::new(expression),
                            index: Box::new(index),
                        },
                        self.span(start),
                    );
                }
                TokenKind::Question => {
                    self.advance();
                    expression = Expr::new(ExprKind::Try(Box::new(expression)), self.span(start));
                }
                TokenKind::KwAs => {
                    self.advance();
                    let target = self.parse_type()?;
                    expression = Expr::new(
                        ExprKind::Cast {
                            operand: Box::new(expression),
                            target,
                        },
                        self.span(start),
                    );
                }
                _ => break,
            }
        }
        Ok(expression)
    }
}

fn assign_op(kind: TokenKind) -> Option<AssignOp> {
    let op = match kind {
        TokenKind::Eq => AssignOp::Assign,
        TokenKind::PlusEq => AssignOp::AddAssign,
        TokenKind::MinusEq => AssignOp::SubtractAssign,
        TokenKind::StarEq => AssignOp::MultiplyAssign,
        TokenKind::SlashEq => AssignOp::DivideAssign,
        TokenKind::PercentEq => AssignOp::RemainderAssign,
        TokenKind::AmpEq => AssignOp::BitAndAssign,
        TokenKind::PipeEq => AssignOp::BitOrAssign,
        TokenKind::CaretEq => AssignOp::BitXorAssign,
        TokenKind::ShlEq => AssignOp::ShiftLeftAssign,
        TokenKind::ShrEq => AssignOp::ShiftRightAssign,
        _ => return None,
    };
    Some(op)
}

fn binary_op(kind: TokenKind) -> Option<(BinaryOp, u8)> {
    let result = match kind {
        TokenKind::PipePipe | TokenKind::KwOr => (BinaryOp::LogicalOr, 1),
        TokenKind::AmpAmp | TokenKind::KwAnd => (BinaryOp::LogicalAnd, 2),
        TokenKind::EqEq => (BinaryOp::Equal, 3),
        TokenKind::BangEq => (BinaryOp::NotEqual, 3),
        TokenKind::Less => (BinaryOp::Less, 4),
        TokenKind::LessEq => (BinaryOp::LessEqual, 4),
        TokenKind::Greater => (BinaryOp::Greater, 4),
        TokenKind::GreaterEq => (BinaryOp::GreaterEqual, 4),
        TokenKind::Pipe => (BinaryOp::BitOr, 5),
        TokenKind::Caret => (BinaryOp::BitXor, 6),
        TokenKind::Amp => (BinaryOp::BitAnd, 7),
        TokenKind::Shl => (BinaryOp::ShiftLeft, 8),
        TokenKind::Shr => (BinaryOp::ShiftRight, 8),
        TokenKind::Plus => (BinaryOp::Add, 9),
        TokenKind::Minus => (BinaryOp::Subtract, 9),
        TokenKind::Star => (BinaryOp::Multiply, 10),
        TokenKind::Slash => (BinaryOp::Divide, 10),
        TokenKind::Percent => (BinaryOp::Remainder, 10),
        _ => return None,
    };
    Some(result)
}

impl Parser {
    pub(crate) fn parse_arguments(&mut self) -> ParseResult<Vec<Expr>> {
        let mut args = Vec::new();
        while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
            args.push(self.parse_expr()?);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        Ok(args)
    }
}
