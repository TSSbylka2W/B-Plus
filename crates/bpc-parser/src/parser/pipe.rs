use super::neuro_soma::make_let;
use super::{ParseResult, Parser};
use crate::ast::{Expr, ExprKind, StmtKind};

impl Parser {
    pub(super) fn pipe_expr(&mut self, left: Expr, right: Expr, start: u32) -> ParseResult<Expr> {
        if let ExprKind::Identifier(name) = &right.kind
            && let Some(index) = self.neuro_somas.iter().position(|soma| soma == name)
        {
            let source = self.aer_source();
            self.ensure_neuro_helper("aer", &source)?;
            let push = self.neuro_sym("aer_push");
            let span = self.span(start);
            let bind_span = self.neuro_next_span();
            let arg_span = self.neuro_next_span();
            let target = self.neuro_expr_int(index as i128);
            let payload = self.neuro_expr_int(1);
            let push_call = self.neuro_call(&push, vec![target, payload]);
            let push_stmt = self.neuro_stmt(StmtKind::Expr(push_call));
            let bind = make_let("__neuro_arg", left, bind_span);
            let callee = Expr::new(ExprKind::Identifier(name.clone()), right.span);
            let arg = Expr::new(ExprKind::Identifier("__neuro_arg".to_owned()), arg_span);
            let call = Expr::new(
                ExprKind::Call {
                    callee: Box::new(callee),
                    args: vec![arg],
                },
                span,
            );
            let tail = self.neuro_stmt(StmtKind::Expr(call));
            let block = self.neuro_block(vec![bind, push_stmt, tail]);
            let block_expr = Expr::new(ExprKind::Block(block), self.neuro_next_span());
            return Ok(block_expr);
        }
        let Expr {
            kind: right_kind,
            span: right_span,
            named_arguments,
        } = right;
        match right_kind {
            ExprKind::Call { callee, mut args } => {
                let mut piped = Vec::with_capacity(args.len() + 1);
                piped.push(left);
                piped.append(&mut args);
                let names = named_arguments.map(|mut names| {
                    names.insert(0, None);
                    names
                });
                Ok(Expr::new(
                    ExprKind::Call {
                        callee,
                        args: piped,
                    },
                    self.span(start),
                )
                .with_named_arguments(names))
            }
            kind if is_callee_expr(&kind) => {
                let callee = Expr::new(kind, right_span);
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
                    right_span,
                    "right-hand side of `~>` or `then` must be a function or call".to_owned(),
                    "write `value ~> f(args)` or `value then f(args)`",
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
