use super::{ParseResult, Parser};
use crate::ast::{Expr, ExprKind, MatchArm};
use bpc_lexer::TokenKind;

impl Parser {
    pub(crate) fn parse_match_expression(&mut self) -> ParseResult<Expr> {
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
