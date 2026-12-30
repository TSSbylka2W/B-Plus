use super::{Parser, ParseResult, Expr, TokenKind, ExprKind};
impl Parser {
    pub(crate) fn parse_postfix(&mut self) -> ParseResult<Expr> {
        let start = self.peek().start();
        let mut expression = self.parse_primary()?;
        loop {
            match self.kind() {
                TokenKind::LParen => {
                    self.advance();
                    let parsed = self.parse_arguments()?;
                    self.expect(TokenKind::RParen, "expected ) after arguments")?;
                    let span = self.span(start);
                    expression = self
                        .finish_call(expression, parsed.expressions, span)?
                        .with_named_arguments(parsed.names);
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
