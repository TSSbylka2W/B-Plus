use super::expr_ops::{assign_op, binary_op, cast_i64};
use super::names::can_start_expr;
use super::{ParseResult, Parser};
use crate::ast::{AssignOp, Expr, ExprKind, UnaryOp};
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
        if op == AssignOp::AddAssign
            && let ExprKind::Identifier(name) = &target.kind
            && let Some(integrate) = self.leaky_integrate(name)
        {
            self.advance();
            let value = self.parse_assign()?;
            let span = self.span(start);
            let mut call = self.neuro_call(&integrate, vec![cast_i64(value, span)]);
            call.span = span;
            return Ok(call);
        }
        let plastic = match &target.kind {
            ExprKind::Index { object, .. } | ExprKind::Member { object, .. } => {
                match &object.kind {
                    ExprKind::Identifier(name) => self.plastic_param(name),
                    _ => None,
                }
            }
            ExprKind::Identifier(name) => self.plastic_param(name),
            _ => None,
        };
        if let Some(is_u4) = plastic
            && matches!(op, AssignOp::AddAssign | AssignOp::SubtractAssign)
        {
            let source = self.saturation_source();
            self.ensure_neuro_helper("saturation", &source)?;
            self.advance();
            let value = self.parse_assign()?;
            let suffix = if op == AssignOp::AddAssign {
                if is_u4 { "sat_add_u4" } else { "sat_add_u8" }
            } else if is_u4 {
                "sat_sub_u4"
            } else {
                "sat_sub_u8"
            };
            let helper = self.neuro_sym(suffix);
            let span = self.span(start);
            let lhs = cast_i64(target.clone(), span);
            let rhs = cast_i64(value, span);
            let call = self.neuro_call(&helper, vec![lhs, rhs]);
            return Ok(Expr::new(
                ExprKind::Assign {
                    target: Box::new(target),
                    op: AssignOp::Assign,
                    value: Box::new(call),
                },
                span,
            ));
        }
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

    pub(crate) fn parse_binary(&mut self, min_precedence: u8) -> ParseResult<Expr> {
        let start = self.peek().start();
        let mut left = self.parse_unary()?;
        loop {
            if self.at(TokenKind::Less) && self.kind_at(1) == TokenKind::TildeArrow {
                if min_precedence > 0 {
                    break;
                }
                self.advance();
                self.advance();
                let right = self.parse_binary(1)?;
                let step = self.neuro_predict_site()?;
                let residual = self.neuro_call(&step, vec![left]);
                left = self.pipe_expr(residual, right, start)?;
                continue;
            }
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
        let op = if matches!(op, UnaryOp::Reference) {
            if self.eat(TokenKind::KwMut).is_some() || self.at_ident_word("plastic") {
                if self.at_ident_word("plastic") {
                    self.advance();
                }
                UnaryOp::MutableReference
            } else {
                UnaryOp::Reference
            }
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
