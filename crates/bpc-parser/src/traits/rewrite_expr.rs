use super::bounds::BoundCalls;
use crate::ast::{Expr, ExprKind};
use std::collections::BTreeMap;

pub(super) struct Dispatch<'a> {
    impl_names: &'a BTreeMap<(String, String, String), String>,
}

impl<'a> Dispatch<'a> {
    pub(super) const fn new(impl_names: &'a BTreeMap<(String, String, String), String>) -> Self {
        Self { impl_names }
    }

    fn resolve(
        &self,
        owner: &str,
        name: &str,
        args: &[Expr],
        locals: &BTreeMap<String, String>,
    ) -> Option<String> {
        let ty = arg_type(args.first()?, locals)?;
        self.impl_names
            .get(&(owner.to_owned(), ty, name.to_owned()))
            .cloned()
    }
}

fn arg_type(expr: &Expr, locals: &BTreeMap<String, String>) -> Option<String> {
    match &expr.kind {
        ExprKind::Identifier(name) => locals.get(name).cloned(),
        ExprKind::Unary { operand, .. }
        | ExprKind::Cast { operand, .. }
        | ExprKind::Paren(operand) => arg_type(operand, locals),
        _ => None,
    }
}

pub(super) fn rewrite_children(
    exprs: &mut [&mut Expr],
    mapping: &BTreeMap<(String, String), String>,
    traits: &BTreeMap<String, String>,
    calls: &BoundCalls,
    dispatch: &Dispatch<'_>,
    locals: &mut BTreeMap<String, String>,
) {
    for expr in exprs {
        rewrite_expr(expr, mapping, traits, calls, dispatch, locals);
    }
}

pub(super) fn rewrite_expr(
    expr: &mut Expr,
    mapping: &BTreeMap<(String, String), String>,
    traits: &BTreeMap<String, String>,
    calls: &BoundCalls,
    dispatch: &Dispatch<'_>,
    locals: &mut BTreeMap<String, String>,
) {
    match &mut expr.kind {
        ExprKind::Call { callee, args } => {
            if let ExprKind::Member { object, name } = &callee.kind
                && let ExprKind::Identifier(owner) = &object.kind
            {
                let actual = mapping
                    .get(&(owner.clone(), name.clone()))
                    .cloned()
                    .or_else(|| dispatch.resolve(owner, name, args, locals))
                    .or_else(|| calls.resolve(owner, name).map(str::to_owned))
                    .or_else(|| traits.get(name).cloned());
                if let Some(actual) = actual {
                    callee.kind = ExprKind::Identifier(actual);
                }
            }
            rewrite_expr(callee, mapping, traits, calls, dispatch, locals);
            for arg in args {
                rewrite_expr(arg, mapping, traits, calls, dispatch, locals);
            }
        }
        ExprKind::Binary { left, right, .. }
        | ExprKind::Index {
            object: left,
            index: right,
        } => {
            rewrite_children(&mut [left, right], mapping, traits, calls, dispatch, locals);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => {
            rewrite_expr(operand, mapping, traits, calls, dispatch, locals);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                rewrite_expr(element, mapping, traits, calls, dispatch, locals);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => {
            rewrite_expr(element, mapping, traits, calls, dispatch, locals);
        }
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                rewrite_expr(&mut field.value, mapping, traits, calls, dispatch, locals);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            rewrite_expr(condition, mapping, traits, calls, dispatch, locals);
            super::rewrite::rewrite_block(then_branch, mapping, traits, calls, dispatch, locals);
            if let Some(branch) = else_branch {
                rewrite_expr(branch, mapping, traits, calls, dispatch, locals);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            rewrite_expr(scrutinee, mapping, traits, calls, dispatch, locals);
            for arm in arms {
                if let Some(guard) = &mut arm.guard {
                    rewrite_expr(guard, mapping, traits, calls, dispatch, locals);
                }
                rewrite_expr(&mut arm.body, mapping, traits, calls, dispatch, locals);
            }
        }
        ExprKind::Block(block) => {
            super::rewrite::rewrite_block(block, mapping, traits, calls, dispatch, locals);
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                rewrite_expr(start, mapping, traits, calls, dispatch, locals);
            }
            if let Some(end) = end {
                rewrite_expr(end, mapping, traits, calls, dispatch, locals);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            rewrite_children(
                &mut [target, value],
                mapping,
                traits,
                calls,
                dispatch,
                locals,
            );
        }
        ExprKind::Cast { operand: value, .. }
        | ExprKind::Return(Some(value))
        | ExprKind::Try(value)
        | ExprKind::Paren(value) => {
            rewrite_expr(value, mapping, traits, calls, dispatch, locals);
        }
        ExprKind::Sizeof(crate::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(crate::ast::SizeofOperand::Expr(inner)) => {
            rewrite_expr(inner, mapping, traits, calls, dispatch, locals);
        }
        _ => {}
    }
}
