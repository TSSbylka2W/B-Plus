use super::{ParseResult, Parser};
use crate::ast::{Expr, ExprKind};

impl Parser {
    pub(super) fn pipe_expr(&mut self, left: Expr, right: Expr, start: u32) -> ParseResult<Expr> {
        match right.kind {
            ExprKind::Call { callee, mut args } => {
                let mut piped = Vec::with_capacity(args.len() + 1);
                piped.push(left);
                piped.append(&mut args);
                Ok(Expr::new(
                    ExprKind::Call {
                        callee,
                        args: piped,
                    },
                    self.span(start),
                ))
            }
            kind if is_callee_expr(&kind) => {
                let callee = Expr::new(kind, right.span);
                Ok(Expr::new(
                    ExprKind::Call {
                        callee: Box::new(callee),
                        args: vec![left],
                    },
                    self.span(start),
                ))
            }
            _ => {
                self.error(
                    right.span,
                    "right-hand side of `~>` must be a function or call".to_owned(),
                    "write `value ~> f` or `value ~> f(args)`",
                );
                Err(())
            }
        }
    }
}

fn is_callee_expr(kind: &ExprKind) -> bool {
    match kind {
        ExprKind::Identifier(_) | ExprKind::Member { .. } | ExprKind::Index { .. } => true,
        ExprKind::Paren(inner) => is_callee_expr(&inner.kind),
        _ => false,
    }
}
