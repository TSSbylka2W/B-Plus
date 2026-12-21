use super::{Binding, Context, Env, ExprKind, Stmt};
use crate::ast::{Block, Expr, Pattern, StmtKind, TypeExpr};
use std::collections::BTreeMap;

impl Context<'_> {
    pub(super) fn walk_scope(&mut self, block: &mut Block, env: &mut Env) {
        env.push(BTreeMap::new());
        let mut output = Vec::with_capacity(block.statements.len());
        for statement in block.statements.drain(..) {
            let mut prelude = Vec::new();
            if let Some(statement) = self.walk_stmt(statement, env, &mut prelude) {
                output.append(&mut prelude);
                output.push(statement);
            } else {
                output.append(&mut prelude);
            }
        }
        block.statements = output;
        env.pop();
    }

    pub(super) fn walk_stmt(
        &mut self,
        mut statement: Stmt,
        env: &mut Env,
        prelude: &mut Vec<Stmt>,
    ) -> Option<Stmt> {
        let span = statement.span;
        match &mut statement.kind {
            StmtKind::Let(let_stmt) => {
                if !self.walk_let(let_stmt, span, env, prelude) {
                    return None;
                }
            }
            StmtKind::Expr(expr) => self.walk_expr(expr, env, prelude),
            StmtKind::ForRange(for_range) => self.walk_for_range(for_range, env, prelude),
            StmtKind::ForC(for_c) => self.walk_for_c(for_c, env, prelude),
            StmtKind::While { condition, body } => {
                self.walk_expr(condition, env, prelude);
                env.push(BTreeMap::new());
                self.walk_scope(body, env);
                env.pop();
            }
            StmtKind::Loop(body) => {
                env.push(BTreeMap::new());
                self.walk_scope(body, env);
                env.pop();
            }
        }
        Some(statement)
    }

    pub(super) fn walk_expr(&mut self, expr: &mut Expr, env: &mut Env, prelude: &mut Vec<Stmt>) {
        if let ExprKind::Call { callee, args } = &mut expr.kind {
            self.walk_call(callee, args, env, prelude);
            return;
        }
        match &mut expr.kind {
            ExprKind::Identifier(name) => {
                if matches!(super::lookup(env, name), Some(Binding::Closure(_))) {
                    let span = expr.span;
                    let message = format!("capturing closure `{name}` can only be called directly");
                    self.error(span, message);
                } else if self.closures.contains_key(name) {
                    let mut probe = Vec::new();
                    let mut copy = env.clone();
                    if self
                        .capture_literal(name, &mut copy, &mut probe, false)
                        .is_some()
                    {
                        let span = expr.span;
                        let message = format!(
                            "capturing closure `{name}` must be bound with let or called immediately"
                        );
                        self.error(span, message);
                    }
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.walk_expr(left, env, prelude);
                self.walk_expr(right, env, prelude);
            }
            ExprKind::Unary { operand, .. }
            | ExprKind::Member {
                object: operand, ..
            } => {
                self.walk_expr(operand, env, prelude);
            }
            ExprKind::Index { object, index } => {
                self.walk_expr(object, env, prelude);
                self.walk_expr(index, env, prelude);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.walk_expr(element, env, prelude);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => {
                self.walk_expr(element, env, prelude);
            }
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    self.walk_expr(&mut field.value, env, prelude);
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.walk_expr(condition, env, prelude);
                env.push(BTreeMap::new());
                self.walk_scope(then_branch, env);
                env.pop();
                if let Some(branch) = else_branch {
                    self.walk_expr(branch, env, prelude);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.walk_expr(scrutinee, env, prelude);
                for arm in arms {
                    env.push(BTreeMap::new());
                    bind_pattern(&arm.pattern, env);
                    if let Some(guard) = &mut arm.guard {
                        self.walk_expr(guard, env, prelude);
                    }
                    self.walk_expr(&mut arm.body, env, prelude);
                    env.pop();
                }
            }
            ExprKind::Block(block) => self.walk_scope(block, env),
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.walk_expr(start, env, prelude);
                }
                if let Some(end) = end {
                    self.walk_expr(end, env, prelude);
                }
            }
            ExprKind::Assign { target, value, .. } => {
                self.walk_expr(target, env, prelude);
                self.walk_expr(value, env, prelude);
            }
            ExprKind::Return(Some(value)) => self.walk_expr(value, env, prelude),
            ExprKind::Try(inner) | ExprKind::Paren(inner) => self.walk_expr(inner, env, prelude),
            ExprKind::Cast { operand, .. } => self.walk_expr(operand, env, prelude),
            ExprKind::Sizeof(crate::ast::SizeofOperand::Expr(inner))
            | ExprKind::Alignof(crate::ast::SizeofOperand::Expr(inner)) => {
                self.walk_expr(inner, env, prelude);
            }
            _ => {}
        }
    }

    fn walk_call(
        &mut self,
        callee: &mut Expr,
        args: &mut Vec<Expr>,
        env: &mut Env,
        prelude: &mut Vec<Stmt>,
    ) {
        let callee_span = callee.span;
        let name = match &callee.kind {
            ExprKind::Identifier(name) => Some(name.clone()),
            _ => None,
        };
        if let Some(name) = &name
            && let Some(Binding::Closure(value)) = super::lookup(env, name)
        {
            for arg in args.iter_mut() {
                self.walk_expr(arg, env, prelude);
            }
            args.extend(value.captures);
            *callee = Expr::new(ExprKind::Identifier(value.function), callee_span);
            return;
        }
        if let Some(name) = &name
            && self.closures.contains_key(name)
            && let Some(value) = self.capture_literal(name, env, prelude, false)
        {
            for arg in args.iter_mut() {
                self.walk_expr(arg, env, prelude);
            }
            args.extend(value.captures);
            return;
        }
        if let Some(name) = &name
            && super::lookup(env, name).is_none()
            && self.functions.contains_key(name)
            && self.specialize_call(name, args, env, prelude, callee)
        {
            return;
        }
        self.walk_expr(callee, env, prelude);
        for arg in args.iter_mut() {
            self.walk_expr(arg, env, prelude);
        }
    }
}

fn bind_pattern(pattern: &Pattern, env: &mut Env) {
    match pattern {
        Pattern::Identifier(name) => {
            if let Some(scope) = env.last_mut() {
                scope.insert(
                    name.clone(),
                    Binding::Value(TypeExpr::Named("i64".to_owned())),
                );
            }
        }
        Pattern::Variant { fields, .. } => {
            for field in fields {
                bind_pattern(field, env);
            }
        }
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::Path(_) => {}
    }
}
