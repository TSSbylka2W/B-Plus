use super::Rules;
use super::domain::State;
use super::expr::Value;
use bpc_parser::ast::{Block, Stmt, StmtKind};

pub struct Outcome {
    pub state: Option<State>,
    pub value: Value,
}

impl Rules<'_> {
    pub fn analyze_block(&mut self, block: &Block, state: State, keep_value: bool) -> Outcome {
        self.push_scope(&state);
        let mut outcome = self.analyze_statements_inner(&block.statements, state, keep_value);
        if keep_value && outcome.state.is_some() {
            self.detach_returned_resource(&outcome.value);
        }
        self.close_scope(outcome.state.as_mut(), block.span);
        outcome
    }

    fn detach_returned_resource(&mut self, value: &super::expr::Value) {
        if let Some(super::expr::ResourceRef::Owned(source)) = &value.resource
            && let Some(frame) = self.scopes.last_mut()
        {
            frame.locals.remove(source);
        }
    }

    pub fn analyze_statements(&mut self, statements: &[Stmt], state: State) -> Outcome {
        let span = statements
            .first()
            .map_or(bpc_diagnostics::ByteSpan::saturating_new(0, 0), |stmt| {
                stmt.span
            });
        self.push_scope(&state);
        let mut outcome = self.analyze_statements_inner(statements, state, false);
        self.close_scope(outcome.state.as_mut(), span);
        outcome
    }

    fn analyze_statements_inner(
        &mut self,
        statements: &[Stmt],
        state: State,
        keep_value: bool,
    ) -> Outcome {
        let mut current = Some(state);
        let mut last_value = Value::plain();
        for (position, statement) in statements.iter().enumerate() {
            let Some(active) = current.take() else {
                break;
            };
            let tail = keep_value && position + 1 == statements.len();
            let outcome = self.analyze_stmt_inner(statement, active, tail);
            last_value = outcome.value;
            current = outcome.state;
            if current.is_none() {
                break;
            }
        }
        current.map_or_else(
            || Outcome {
                state: None,
                value: Value {
                    diverged: true,
                    ..Value::plain()
                },
            },
            |state| Outcome {
                state: Some(state),
                value: if keep_value {
                    last_value
                } else {
                    Value::plain()
                },
            },
        )
    }

    pub(super) fn analyze_stmt(&mut self, statement: &Stmt, state: State) -> Outcome {
        self.analyze_stmt_inner(statement, state, false)
    }

    fn analyze_stmt_inner(&mut self, statement: &Stmt, state: State, tail: bool) -> Outcome {
        match &statement.kind {
            StmtKind::Let(let_stmt) => self.analyze_let(statement, let_stmt, state),
            StmtKind::Expr(expr) => {
                let mut state = state;
                let value = self.eval_expr(expr, &mut state, false);
                if !tail {
                    self.check_discarded_bool(expr);
                }
                self.consume_value(&value, &state, expr.span);
                if value.diverged {
                    Outcome {
                        state: None,
                        value: Value {
                            diverged: true,
                            ..Value::plain()
                        },
                    }
                } else {
                    Outcome {
                        state: Some(state),
                        value,
                    }
                }
            }
            StmtKind::ForRange(for_range) => {
                self.analyze_for_range(statement.span, for_range, state)
            }
            StmtKind::ForC(for_c) => {
                let init = self.analyze_stmt(&for_c.init, state);
                let Some(state) = init.state else {
                    return Outcome {
                        state: None,
                        value: Value::plain(),
                    };
                };
                self.analyze_while_loop(
                    &for_c.condition,
                    &for_c.body,
                    state,
                    Some(&for_c.step),
                    statement.span,
                )
            }
            StmtKind::While { condition, body } => {
                self.analyze_while_loop(condition, body, state, None, statement.span)
            }
            StmtKind::Loop(body) => self.analyze_loop(body, state, statement.span),
        }
    }
}
