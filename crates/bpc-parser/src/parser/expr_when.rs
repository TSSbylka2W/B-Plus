use super::{ParseResult, Parser};
use crate::ast::{Block, Expr, ExprKind, Stmt, StmtKind};
use bpc_diagnostics::ByteSpan;
use bpc_lexer::TokenKind;

struct WhenArm {
    condition: Option<Expr>,
    value: Expr,
}

impl Parser {
    pub(crate) fn parse_when_expression(&mut self) -> ParseResult<Expr> {
        self.nested(Self::parse_when_expression_inner)
    }

    fn parse_when_expression_inner(&mut self) -> ParseResult<Expr> {
        let keyword = self.expect(TokenKind::KwWhen, "expected when")?;
        self.expect(TokenKind::LBrace, "expected { after when")?;
        let mut arms = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated when expression")?;
            }
            arms.push(self.parse_when_arm()?);
            let _ = self.eat(TokenKind::Comma);
        }
        let close = self.expect(TokenKind::RBrace, "expected } after when arms")?;
        let span = self.span(keyword.start()).merge(close.span());
        self.build_when(arms, span)
    }

    fn parse_when_arm(&mut self) -> ParseResult<WhenArm> {
        let condition = if self.at_when_wildcard() {
            self.advance();
            None
        } else {
            Some(self.with_struct_literal(false, Self::parse_expr)?)
        };
        self.expect(TokenKind::FatArrow, "expected => after when condition")?;
        let value = self.parse_expr()?;
        Ok(WhenArm { condition, value })
    }

    fn at_when_wildcard(&self) -> bool {
        matches!(
            self.kind(),
            TokenKind::Underscore | TokenKind::UnderscoreTok
        ) || (self.at(TokenKind::Identifier)
            && matches!(self.text(self.peek()), "_" | "otherwise"))
    }

    fn build_when(&mut self, mut arms: Vec<WhenArm>, span: ByteSpan) -> ParseResult<Expr> {
        let Some(fallback) = arms.pop() else {
            self.when_error(span);
            return Err(());
        };
        if fallback.condition.is_some() {
            self.when_error(span);
            return Err(());
        }
        if arms.iter().any(|arm| arm.condition.is_none()) {
            self.when_error(span);
            return Err(());
        }
        let mut result = fallback.value;
        for arm in arms.into_iter().rev() {
            let Some(condition) = arm.condition else {
                self.when_error(span);
                return Err(());
            };
            let value_span = arm.value.span;
            let then_branch = Block {
                statements: vec![Stmt::new(StmtKind::Expr(arm.value), value_span)],
                span: value_span,
            };
            let arm_span = condition.span.merge(result.span);
            result = Expr::new(
                ExprKind::If {
                    condition: Box::new(condition),
                    then_branch,
                    else_branch: Some(Box::new(result)),
                },
                arm_span,
            );
        }
        Ok(result)
    }

    fn when_error(&mut self, span: ByteSpan) {
        self.error_code(
            "E0335",
            span,
            "when expression must end with a `_ => value` or `otherwise => value` fallback arm"
                .to_owned(),
            "add a final `_ => value` or `otherwise => value` arm",
        );
    }
}
