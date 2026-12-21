use super::{Env, Rules};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, ExprKind, UnaryOp};
use bpc_resolver::DefKind;
use bpc_typecheck::Ty;

impl Rules<'_> {
    fn arena_repeated_elements(&mut self, expr: &Expr, env: &mut Env) -> bool {
        match &expr.kind {
            ExprKind::Array(elements) => {
                for element in elements {
                    if self.arena_expr(element, env) {
                        self.report_escape(element.span);
                    }
                }
            }
            ExprKind::ArrayRepeat { element, .. } if self.arena_expr(element, env) => {
                self.report_escape(element.span);
            }
            _ => {}
        }
        false
    }

    pub(super) fn arena_expr(&mut self, expr: &Expr, env: &mut Env) -> bool {
        match &expr.kind {
            ExprKind::Literal(_)
            | ExprKind::Break
            | ExprKind::Continue
            | ExprKind::Sizeof(_)
            | ExprKind::Alignof(_) => false,
            ExprKind::Identifier(_) => self
                .var_def(expr)
                .is_some_and(|def| env.derived.contains(&def) || env.arenas.contains_key(&def)),
            ExprKind::Binary { left, right, .. } => {
                let _ = self.arena_expr(left, env);
                let _ = self.arena_expr(right, env);
                false
            }
            ExprKind::Unary { op, operand } => {
                let inner = self.arena_expr(operand, env);
                match op {
                    UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => inner,
                    _ => false,
                }
            }
            ExprKind::Call { callee, args } => self.arena_call(expr, callee, args, env),
            ExprKind::Member { object, .. } => {
                let inner = self.arena_expr(object, env);
                inner && pointer_ty(&self.expr_ty(expr))
            }
            ExprKind::Index { object, index } => {
                let inner = self.arena_expr(object, env);
                let _ = self.arena_expr(index, env);
                inner
            }
            ExprKind::Array(_) | ExprKind::ArrayRepeat { .. } => {
                self.arena_repeated_elements(expr, env)
            }
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    if self.arena_expr(&field.value, env) {
                        self.report_escape(field.value.span);
                    }
                }
                false
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let _ = self.arena_expr(condition, env);
                let mut then_env = env.clone();
                let then_value = self.arena_block(then_branch, &mut then_env);
                let mut else_value = false;
                if let Some(branch) = else_branch {
                    let mut else_env = env.clone();
                    else_value = self.arena_expr(branch, &mut else_env);
                    env.derived.extend(else_env.derived);
                }
                env.derived.extend(then_env.derived);
                then_value || else_value
            }
            ExprKind::Match { scrutinee, arms } => {
                let _ = self.arena_expr(scrutinee, env);
                let mut value = false;
                for arm in arms {
                    let mut inner = env.clone();
                    if let Some(guard) = &arm.guard {
                        let _ = self.arena_expr(guard, &mut inner);
                    }
                    value |= self.arena_expr(&arm.body, &mut inner);
                    env.derived.extend(inner.derived);
                }
                value
            }
            ExprKind::Block(block) => {
                let mut inner = env.clone();
                let value = self.arena_block(block, &mut inner);
                env.derived.extend(inner.derived);
                value
            }
            ExprKind::Range { start, end, .. } => {
                self.arena_range(start.as_deref(), end.as_deref(), env)
            }
            ExprKind::Assign { target, value, .. } => self.arena_assign(target, value, env),
            ExprKind::Return(value) => {
                if let Some(value) = value
                    && self.arena_expr(value, env)
                {
                    self.report_escape(expr.span);
                }
                false
            }
            ExprKind::Try(inner) | ExprKind::Paren(inner) => self.arena_expr(inner, env),
            ExprKind::Cast { operand, .. } => self.arena_expr(operand, env),
        }
    }

    fn arena_range(&mut self, start: Option<&Expr>, end: Option<&Expr>, env: &mut Env) -> bool {
        if let Some(start) = start {
            let _ = self.arena_expr(start, env);
        }
        if let Some(end) = end {
            let _ = self.arena_expr(end, env);
        }
        false
    }

    fn arena_call(&mut self, expr: &Expr, callee: &Expr, args: &[Expr], env: &mut Env) -> bool {
        let name = if let ExprKind::Identifier(name) = &callee.kind {
            Some(name.as_str())
        } else {
            let _ = self.arena_expr(callee, env);
            None
        };
        let mut any_derived = false;
        for arg in args {
            let derived = self.arena_expr(arg, env);
            if derived {
                any_derived = true;
                if name == Some("thread_spawn") {
                    self.report_escape(arg.span);
                }
            }
        }
        if name == Some("__bpc_arena_alloc") {
            return true;
        }
        if matches!(name, Some("thread_spawn")) {
            return false;
        }
        any_derived && pointer_ty(&self.expr_ty(expr))
    }

    fn arena_assign(&mut self, target: &Expr, value: &Expr, env: &mut Env) -> bool {
        let value_derived = self.arena_expr(value, env);
        match &target.kind {
            ExprKind::Identifier(_) => {
                let Some(def) = self.var_def(target) else {
                    return value_derived;
                };
                if matches!(
                    self.def_kind(def),
                    Some(DefKind::Global | DefKind::StateVariable)
                ) {
                    if value_derived {
                        self.report_escape(target.span);
                    }
                } else if value_derived {
                    env.derived.insert(def);
                } else {
                    env.derived.remove(&def);
                }
            }
            ExprKind::Paren(inner) => return self.arena_assign(inner, value, env),
            _ => {
                let _ = self.arena_expr(target, env);
                if value_derived {
                    self.report_escape(target.span);
                }
            }
        }
        value_derived
    }

    fn report_escape(&mut self, span: ByteSpan) {
        self.report(
            "E0441",
            "pointer or reference to arena data escapes its arena lifetime".to_owned(),
            span,
            "keep arena pointers inside the function and out of returns, aggregates, globals and threads",
        );
    }
}

fn pointer_ty(ty: &Ty) -> bool {
    matches!(ty, Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_))
}
