use super::Context;
use super::alloc_ownership_live::{
    Live, alias_target, is_alloc_call, null_tested, report_leaks, transfers,
};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, Stmt, StmtKind};

pub(super) struct Analysis<'a, 'b> {
    pub(super) ctx: &'a Context<'b>,
    pub(super) out: &'a mut Vec<Diagnostic>,
}

impl Analysis<'_, '_> {
    pub(super) fn block(&mut self, block: &Block, mut live: Live) -> Option<Live> {
        let mut reachable = true;
        for statement in &block.statements {
            if !reachable {
                break;
            }
            if self.stmt(statement, &mut live) {
                continue;
            }
            reachable = false;
        }
        reachable.then_some(live)
    }

    fn stmt(&mut self, statement: &Stmt, live: &mut Live) -> bool {
        match &statement.kind {
            StmtKind::Let(binding) => {
                let Some(init) = &binding.init else {
                    return true;
                };
                if let Some(allocator) = is_alloc_call(init) {
                    let _ = allocator;
                    live.add(binding.name.clone(), binding.name.clone(), statement.span);
                } else if let Some(target) = alias_target(init, live) {
                    live.alias(binding.name.clone(), &target);
                } else {
                    self.expr(init, live);
                }
                true
            }
            StmtKind::Expr(expr) => self.expr_returns(expr, live),
            StmtKind::ForRange(for_range) => {
                self.expr(&for_range.start, live);
                self.expr(&for_range.end, live);
                let inner = live.clone_shallow();
                let _ = self.block(&for_range.body, inner);
                true
            }
            StmtKind::ForC(for_c) => {
                let mut inner = live.clone_shallow();
                let _ = self.stmt(&for_c.init, &mut inner);
                self.expr(&for_c.condition, &mut inner);
                let _ = self.block(&for_c.body, inner);
                true
            }
            StmtKind::While { condition, body } => {
                self.expr(condition, live);
                let inner = live.clone_shallow();
                let _ = self.block(body, inner);
                true
            }
            StmtKind::Loop(body) => {
                let inner = live.clone_shallow();
                let _ = self.block(body, inner);
                true
            }
        }
    }

    fn expr_returns(&mut self, expr: &Expr, live: &mut Live) -> bool {
        match &expr.kind {
            ExprKind::Return(value) => {
                let mut remaining = live.clone_shallow();
                if let Some(value) = value {
                    let transferred = transfers(value, &remaining);
                    for id in transferred {
                        remaining.remove_id(id);
                    }
                    self.expr(value, &mut remaining);
                }
                report_leaks(self.ctx, self.out, &mut remaining);
                false
            }
            ExprKind::Break | ExprKind::Continue => false,
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => self.if_stmt(condition, then_branch, else_branch.as_deref(), live),
            ExprKind::Block(block) => {
                let result = self.block(block, live.clone_shallow());
                result.is_some_and(|after| {
                    *live = after;
                    true
                })
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee, live);
                let mut continuation: Option<Live> = None;
                for arm in arms {
                    let branch = live.clone_shallow();
                    let Some(result) = self.expr_value_opt(&arm.body, branch) else {
                        continue;
                    };
                    continuation = Some(match continuation {
                        Some(existing) => Live::merge(&existing, &result),
                        None => result,
                    });
                }
                continuation.is_some_and(|after| {
                    *live = after;
                    true
                })
            }
            _ => {
                self.expr(expr, live);
                true
            }
        }
    }

    fn if_stmt(
        &mut self,
        condition: &Expr,
        then_branch: &Block,
        else_branch: Option<&Expr>,
        live: &mut Live,
    ) -> bool {
        self.expr(condition, live);
        let null_name = null_tested(condition, live);
        let mut then_live = live.clone_shallow();
        if let Some(name) = &null_name
            && let Some(id) = then_live.ids.get(name).copied()
        {
            then_live.remove_id(id);
        }
        let then_result = self.block(then_branch, then_live);
        let else_result = match else_branch {
            Some(Expr {
                kind: ExprKind::Block(block),
                ..
            }) => self.block(block, live.clone_shallow()),
            Some(branch) => self.expr_value_opt(branch, live.clone_shallow()),
            None => Some(live.clone_shallow()),
        };
        let combined = match (then_result, else_result) {
            (Some(a), Some(b)) => Some(Live::merge(&a, &b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        combined.is_some_and(|after| {
            *live = after;
            true
        })
    }

    fn expr_value_opt(&mut self, expr: &Expr, live: Live) -> Option<Live> {
        match &expr.kind {
            ExprKind::Block(block) => self.block(block, live),
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let mut current = live;
                if self.if_stmt(condition, then_branch, else_branch.as_deref(), &mut current) {
                    Some(current)
                } else {
                    None
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                let mut current = live;
                self.expr(scrutinee, &mut current);
                let mut continuation: Option<Live> = None;
                for arm in arms {
                    let branch = current.clone_shallow();
                    let Some(result) = self.expr_value_opt(&arm.body, branch) else {
                        continue;
                    };
                    continuation = Some(match continuation {
                        Some(existing) => Live::merge(&existing, &result),
                        None => result,
                    });
                }
                continuation
            }
            ExprKind::Return(_) => {
                let mut current = live;
                self.expr_returns(expr, &mut current);
                None
            }
            _ => {
                let mut current = live;
                self.expr(expr, &mut current);
                Some(current)
            }
        }
    }

    fn expr(&mut self, expr: &Expr, live: &mut Live) {
        match &expr.kind {
            ExprKind::Call { callee, args } => {
                if matches!(&callee.kind, ExprKind::Identifier(name) if name == "mem_free")
                    && let Some(first) = args.first()
                {
                    live.free_mentions(first);
                    return;
                }
                self.expr(callee, live);
                for arg in args {
                    self.expr(arg, live);
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.expr(left, live);
                self.expr(right, live);
            }
            ExprKind::Unary { operand, .. }
            | ExprKind::Paren(operand)
            | ExprKind::Try(operand)
            | ExprKind::Cast { operand, .. } => self.expr(operand, live),
            ExprKind::Member { object, .. } => self.expr(object, live),
            ExprKind::Index { object, index } => {
                self.expr(object, live);
                self.expr(index, live);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.expr(element, live);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => self.expr(element, live),
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    self.expr(&field.value, live);
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let _ = self.if_stmt(condition, then_branch, else_branch.as_deref(), live);
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee, live);
                for arm in arms {
                    let branch = live.clone_shallow();
                    let _ = self.expr_value_opt(&arm.body, branch);
                }
            }
            ExprKind::Block(block) => {
                let _ = self.block(block, live.clone_shallow());
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.expr(start, live);
                }
                if let Some(end) = end {
                    self.expr(end, live);
                }
            }
            ExprKind::Assign { target, value, .. } => {
                let transferred = transfers(value, live);
                self.expr(target, live);
                self.expr(value, live);
                for id in transferred {
                    live.remove_id(id);
                }
            }
            ExprKind::Return(Some(value)) => self.expr(value, live),
            _ => {}
        }
    }
}
