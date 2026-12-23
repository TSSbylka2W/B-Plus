use super::Parser;
use crate::ast::{Block, Expr, ExprKind, Literal, Stmt, StmtKind};

impl Parser {
    pub(crate) fn rewrite_spike_returns(&mut self, block: &mut Block, spike: &str) {
        for statement in &mut block.statements {
            self.rewrite_stmt_spike(statement, spike);
        }
    }

    fn rewrite_stmt_spike(&mut self, statement: &mut Stmt, spike: &str) {
        match &mut statement.kind {
            StmtKind::Expr(expr) => self.rewrite_expr_spike(expr, spike),
            StmtKind::ForRange(for_range) => {
                self.rewrite_expr_spike(&mut for_range.start, spike);
                self.rewrite_expr_spike(&mut for_range.end, spike);
                self.rewrite_spike_returns(&mut for_range.body, spike);
            }
            StmtKind::ForC(for_c) => {
                self.rewrite_stmt_spike(&mut for_c.init, spike);
                self.rewrite_expr_spike(&mut for_c.condition, spike);
                self.rewrite_stmt_spike(&mut for_c.step, spike);
                self.rewrite_spike_returns(&mut for_c.body, spike);
            }
            StmtKind::While { condition, body } => {
                self.rewrite_expr_spike(condition, spike);
                self.rewrite_spike_returns(body, spike);
            }
            StmtKind::Loop(body) => self.rewrite_spike_returns(body, spike),
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &mut let_stmt.init {
                    self.rewrite_expr_spike(init, spike);
                }
            }
        }
    }

    fn rewrite_expr_spike(&mut self, expr: &mut Expr, spike: &str) {
        match &mut expr.kind {
            ExprKind::Return(Some(value)) => {
                if matches!(value.kind, ExprKind::Literal(Literal::Bool(true))) {
                    let span = self.neuro_next_span();
                    let callee = Expr::new(ExprKind::Identifier(spike.to_owned()), span);
                    value.kind = ExprKind::Call {
                        callee: Box::new(callee),
                        args: Vec::new(),
                    };
                }
                self.rewrite_expr_spike(value, spike);
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.rewrite_expr_spike(condition, spike);
                self.rewrite_spike_returns(then_branch, spike);
                if let Some(branch) = else_branch {
                    self.rewrite_expr_spike(branch, spike);
                }
            }
            ExprKind::Block(block) => self.rewrite_spike_returns(block, spike),
            ExprKind::Binary { left, right, .. } => {
                self.rewrite_expr_spike(left, spike);
                self.rewrite_expr_spike(right, spike);
            }
            ExprKind::Unary { operand, .. } => self.rewrite_expr_spike(operand, spike),
            ExprKind::Paren(inner) | ExprKind::Try(inner) => {
                self.rewrite_expr_spike(inner, spike);
            }
            _ => {}
        }
    }
}
