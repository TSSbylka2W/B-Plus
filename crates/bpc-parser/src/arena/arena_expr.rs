use super::{Arena, Rewriter};
use crate::ast::{
    Expr, ExprKind, FieldInit, ForCStmt, ForRangeStmt, MatchArm, SizeofOperand, Stmt, TypeExpr,
    UnaryOp,
};
use bpc_diagnostics::ByteSpan;
use std::collections::BTreeMap;

impl Rewriter {
    pub(super) fn for_range(
        &mut self,
        for_range: &mut ForRangeStmt,
        env: &BTreeMap<String, Arena>,
    ) {
        for_range.start = self.expr(&for_range.start, env);
        for_range.end = self.expr(&for_range.end, env);
        for_range.body = self.block(&for_range.body, env);
    }

    pub(super) fn for_c(&mut self, for_c: &mut ForCStmt, env: &BTreeMap<String, Arena>) {
        let mut inner = env.clone();
        let mut init = Vec::new();
        let mut single: Stmt = for_c.init.as_ref().clone();
        init.extend(self.statement(&single, &mut inner));
        if let Some(first) = init.first().cloned() {
            single = first;
        }
        *for_c.init = single;
        for_c.condition = self.expr(&for_c.condition, &inner);
        let step: Stmt = for_c.step.as_ref().clone();
        let _ = self.statement(&step, &mut inner);
        *for_c.step = step;
        for_c.body = self.block(&for_c.body, &inner);
    }

    pub(crate) fn expr(&mut self, expr: &Expr, env: &BTreeMap<String, Arena>) -> Expr {
        let span = expr.span;
        let kind = match &expr.kind {
            ExprKind::Literal(literal) => ExprKind::Literal(literal.clone()),
            ExprKind::Identifier(name) => ExprKind::Identifier(name.clone()),
            ExprKind::Binary { op, left, right } => ExprKind::Binary {
                op: *op,
                left: Box::new(self.expr(left, env)),
                right: Box::new(self.expr(right, env)),
            },
            ExprKind::Unary { op, operand } => ExprKind::Unary {
                op: *op,
                operand: Box::new(self.expr(operand, env)),
            },
            ExprKind::Call { callee, args } => {
                return self.call(expr, callee, args, env);
            }
            ExprKind::Member { object, name } => ExprKind::Member {
                object: Box::new(self.expr(object, env)),
                name: name.clone(),
            },
            ExprKind::Index { object, index } => ExprKind::Index {
                object: Box::new(self.expr(object, env)),
                index: Box::new(self.expr(index, env)),
            },
            ExprKind::Array(elements) => ExprKind::Array(
                elements
                    .iter()
                    .map(|element| self.expr(element, env))
                    .collect(),
            ),
            ExprKind::ArrayRepeat { element, count } => ExprKind::ArrayRepeat {
                element: Box::new(self.expr(element, env)),
                count: *count,
            },
            ExprKind::StructLiteral { name, fields } => ExprKind::StructLiteral {
                name: name.clone(),
                fields: fields
                    .iter()
                    .map(|field| FieldInit {
                        name: field.name.clone(),
                        value: self.expr(&field.value, env),
                    })
                    .collect(),
            },
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => ExprKind::If {
                condition: Box::new(self.expr(condition, env)),
                then_branch: self.block(then_branch, env),
                else_branch: else_branch
                    .as_ref()
                    .map(|branch| Box::new(self.expr(branch, env))),
            },
            ExprKind::Match { scrutinee, arms } => ExprKind::Match {
                scrutinee: Box::new(self.expr(scrutinee, env)),
                arms: arms
                    .iter()
                    .map(|arm| MatchArm {
                        pattern: arm.pattern.clone(),
                        guard: arm.guard.as_ref().map(|guard| self.expr(guard, env)),
                        body: self.expr(&arm.body, env),
                        span: arm.span,
                    })
                    .collect(),
            },
            ExprKind::Block(block) => ExprKind::Block(self.block(block, env)),
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => ExprKind::Range {
                start: start.as_ref().map(|value| Box::new(self.expr(value, env))),
                end: end.as_ref().map(|value| Box::new(self.expr(value, env))),
                inclusive: *inclusive,
            },
            ExprKind::Assign { target, op, value } => ExprKind::Assign {
                target: Box::new(self.expr(target, env)),
                op: *op,
                value: Box::new(self.expr(value, env)),
            },
            ExprKind::Return(value) => {
                ExprKind::Return(value.as_ref().map(|value| Box::new(self.expr(value, env))))
            }
            ExprKind::Break => ExprKind::Break,
            ExprKind::Continue => ExprKind::Continue,
            ExprKind::Try(inner) => ExprKind::Try(Box::new(self.expr(inner, env))),
            ExprKind::Sizeof(operand) => ExprKind::Sizeof(self.sizeof(operand, env)),
            ExprKind::Alignof(operand) => ExprKind::Alignof(self.sizeof(operand, env)),
            ExprKind::Cast { operand, target } => ExprKind::Cast {
                operand: Box::new(self.expr(operand, env)),
                target: super::rewrite_ty(target),
            },
            ExprKind::Paren(inner) => ExprKind::Paren(Box::new(self.expr(inner, env))),
        };
        Expr::new(kind, span)
    }

    fn sizeof(&mut self, operand: &SizeofOperand, env: &BTreeMap<String, Arena>) -> SizeofOperand {
        match operand {
            SizeofOperand::Type(ty) => SizeofOperand::Type(super::rewrite_ty(ty)),
            SizeofOperand::Expr(inner) => SizeofOperand::Expr(Box::new(self.expr(inner, env))),
        }
    }

    fn call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        env: &BTreeMap<String, Arena>,
    ) -> Expr {
        if let ExprKind::Identifier(name) = &callee.kind
            && name == "arena_alloc"
            && let Some((arena_name, size, span)) = alloc_args(args)
            && let Some(info) = env.get(&arena_name)
        {
            let callee = self.ident("__bpc_arena_alloc".to_owned());
            let mut arena_ref = self.ident(arena_name);
            arena_ref.span = span;
            let arena_arg = Expr::new(
                ExprKind::Unary {
                    op: UnaryOp::MutableReference,
                    operand: Box::new(arena_ref),
                },
                self.span(),
            );
            let mut offset_ref = self.ident(info.offset.clone());
            offset_ref.span = self.span();
            let offset_arg = Expr::new(
                ExprKind::Unary {
                    op: UnaryOp::MutableReference,
                    operand: Box::new(offset_ref),
                },
                self.span(),
            );
            let size_arg = self.expr(size, env);
            let capacity = self.int(info.capacity);
            return Expr::new(
                ExprKind::Call {
                    callee: Box::new(callee),
                    args: vec![arena_arg, offset_arg, size_arg, capacity],
                },
                expr.span,
            );
        }
        let callee = self.expr(callee, env);
        let args = args.iter().map(|arg| self.expr(arg, env)).collect();
        Expr::new(
            ExprKind::Call {
                callee: Box::new(callee),
                args,
            },
            expr.span,
        )
        .with_named_arguments(expr.named_arguments.clone())
    }
}

pub(super) fn arena_capacity(ty: &TypeExpr) -> Option<u64> {
    let TypeExpr::Named(name) = ty else {
        return None;
    };
    let inner = name
        .strip_prefix("Arena<")
        .or_else(|| name.strip_prefix("arena<"))?
        .strip_suffix('>')?;
    inner.replace('_', "").parse::<u64>().ok()
}

pub(super) fn is_arena_new(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Paren(inner) => is_arena_new(inner),
        ExprKind::Call { callee, .. } => match &callee.kind {
            ExprKind::Identifier(name) => name == "arena_new" || name.starts_with("arena_new::<"),
            ExprKind::Member { object, name } => {
                name == "new"
                    && matches!(&object.kind, ExprKind::Identifier(base)
                        if base == "Arena" || base.starts_with("Arena::<") || base.starts_with("Arena<"))
            }
            _ => false,
        },
        _ => false,
    }
}

fn alloc_args(args: &[Expr]) -> Option<(String, &Expr, ByteSpan)> {
    let first = args.first()?;
    let size = args.get(1)?;
    let (inner, span) = match &first.kind {
        ExprKind::Unary {
            op: UnaryOp::MutableReference | UnaryOp::Reference,
            operand,
        } => (strip_paren(operand), first.span),
        ExprKind::Identifier(_) => (strip_paren(first), first.span),
        _ => return None,
    };
    let ExprKind::Identifier(name) = &inner.kind else {
        return None;
    };
    Some((name.clone(), size, span))
}

fn strip_paren(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Paren(inner) => strip_paren(inner),
        _ => expr,
    }
}
