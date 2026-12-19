use super::Context;
use super::types::{Derive, Leaf, TypeBody, TypeDef, Variant, classify};
use crate::ast::{BinaryOp, Expr, ExprKind, MatchArm, Pattern, Stmt, TypeExpr};

pub(super) fn helper(ctx: &mut Context<'_>, def: &TypeDef) -> Option<Vec<Stmt>> {
    let left = ctx.builder.ident("x");
    let right = ctx.builder.ident("y");
    let body = eq_body(ctx, def, &left, &right)?;
    Some(vec![ctx.builder.return_stmt(body)])
}

fn eq_body(ctx: &mut Context<'_>, def: &TypeDef, left: &Expr, right: &Expr) -> Option<Expr> {
    match &def.body {
        TypeBody::Struct(fields) => {
            let mut terms = Vec::with_capacity(fields.len());
            for field in fields {
                let a = ctx.builder.member(left.clone(), &field.name);
                let b = ctx.builder.member(right.clone(), &field.name);
                terms.push(eq_value(ctx, a, b, &field.ty)?);
            }
            Some(conjunction(ctx, terms))
        }
        TypeBody::Enum(variants) => {
            if variants.is_empty() {
                return Some(ctx.builder.boolean(true));
            }
            compare_enum(ctx, def, variants, left, right)
        }
    }
}

fn compare_enum(
    ctx: &mut Context<'_>,
    def: &TypeDef,
    variants: &[Variant],
    left: &Expr,
    right: &Expr,
) -> Option<Expr> {
    let mut arms = Vec::with_capacity(variants.len());
    for variant in variants {
        let mut left_bindings = Vec::with_capacity(variant.fields.len());
        for index in 0..variant.fields.len() {
            left_bindings.push(Pattern::Identifier(format!("__bpc_l_{index}")));
        }
        let pattern = if variant.fields.is_empty() {
            Pattern::Path(vec![def.name.clone(), variant.name.clone()])
        } else {
            Pattern::Variant {
                path: vec![def.name.clone(), variant.name.clone()],
                fields: left_bindings,
            }
        };
        let body = compare_against(ctx, def, variant, variants, right)?;
        let span = ctx.builder.span();
        arms.push(MatchArm {
            pattern,
            guard: None,
            body,
            span,
        });
    }
    Some(ctx.builder.expr(ExprKind::Match {
        scrutinee: Box::new(left.clone()),
        arms,
    }))
}

fn compare_against(
    ctx: &mut Context<'_>,
    def: &TypeDef,
    variant: &Variant,
    variants: &[Variant],
    right: &Expr,
) -> Option<Expr> {
    let mut arms = Vec::with_capacity(variants.len());
    for other in variants {
        let same = other.name == variant.name && other.fields.len() == variant.fields.len();
        let pattern = if other.fields.is_empty() {
            Pattern::Path(vec![def.name.clone(), other.name.clone()])
        } else {
            let fields = (0..other.fields.len())
                .map(|index| {
                    if same {
                        Pattern::Identifier(format!("__bpc_r_{index}"))
                    } else {
                        Pattern::Wildcard
                    }
                })
                .collect();
            Pattern::Variant {
                path: vec![def.name.clone(), other.name.clone()],
                fields,
            }
        };
        let body = if !same {
            ctx.builder.boolean(false)
        } else if variant.fields.is_empty() {
            ctx.builder.boolean(true)
        } else {
            let mut terms = Vec::with_capacity(variant.fields.len());
            for (index, ty) in variant.fields.iter().enumerate() {
                let a = ctx.builder.ident(&format!("__bpc_l_{index}"));
                let b = ctx.builder.ident(&format!("__bpc_r_{index}"));
                terms.push(eq_value(ctx, a, b, ty)?);
            }
            conjunction(ctx, terms)
        };
        let span = ctx.builder.span();
        arms.push(MatchArm {
            pattern,
            guard: None,
            body,
            span,
        });
    }
    Some(ctx.builder.expr(ExprKind::Match {
        scrutinee: Box::new(right.clone()),
        arms,
    }))
}

fn conjunction(ctx: &mut Context<'_>, mut terms: Vec<Expr>) -> Expr {
    if terms.is_empty() {
        return ctx.builder.boolean(true);
    }
    let mut current = terms.remove(0);
    for term in terms {
        current = ctx.builder.binary(BinaryOp::LogicalAnd, current, term);
    }
    current
}

fn eq_value(ctx: &mut Context<'_>, left: Expr, right: Expr, ty: &TypeExpr) -> Option<Expr> {
    let Some(leaf) = classify(ty) else {
        let _ = ctx.unsupported(ty, Derive::Eq);
        return None;
    };
    match leaf {
        Leaf::Int | Leaf::Bool | Leaf::Float => {
            Some(ctx.builder.binary(BinaryOp::Equal, left, right))
        }
        Leaf::String => {
            let compared = ctx.builder.call_name("strcmp", vec![left, right]);
            let zero = ctx.builder.int(0);
            Some(ctx.builder.binary(BinaryOp::Equal, compared, zero))
        }
        Leaf::Array { length, element } => eq_array(ctx, left, right, length, element),
        Leaf::Named(name) => {
            let helper = ctx.helper_for(name, Derive::Eq)?;
            Some(ctx.builder.call_name(&helper, vec![left, right]))
        }
    }
}

fn eq_array(
    ctx: &mut Context<'_>,
    left: Expr,
    right: Expr,
    length: u64,
    element: &TypeExpr,
) -> Option<Expr> {
    if length == 0 {
        return Some(ctx.builder.boolean(true));
    }
    let left_name = ctx.temp("eq_left");
    let right_name = ctx.temp("eq_right");
    let ok_name = ctx.temp("eq_ok");
    let index = ctx.temp("eq_i");
    let array_ty = TypeExpr::Array {
        length: Some(length.to_string()),
        element: Box::new(element.clone()),
    };
    let bool_ty = TypeExpr::Named("bool".to_owned());
    let left_init = ctx
        .builder
        .let_var(&left_name, array_ty.clone(), Some(left));
    let right_init = ctx.builder.let_var(&right_name, array_ty, Some(right));
    let ok_init = {
        let truth = ctx.builder.boolean(true);
        ctx.builder.let_var(&ok_name, bool_ty, Some(truth))
    };
    let left_object = ctx.builder.ident(&left_name);
    let left_index = ctx.builder.ident(&index);
    let l_item = ctx.builder.index(left_object, left_index);
    let right_object = ctx.builder.ident(&right_name);
    let right_index = ctx.builder.ident(&index);
    let r_item = ctx.builder.index(right_object, right_index);
    let same = eq_value(ctx, l_item, r_item, element)?;
    let mismatch = ctx.builder.not(same);
    let false_value = ctx.builder.boolean(false);
    let ok_target = ctx.builder.ident(&ok_name);
    let clear = ctx.builder.assign_stmt(ok_target, false_value);
    let inner_if = ctx.builder.if_stmt(mismatch, vec![clear]);
    let guard = ctx.builder.ident(&ok_name);
    let outer_if = ctx.builder.if_stmt(guard, vec![inner_if]);
    let start = ctx.builder.int(0);
    let end = ctx.builder.int(i64::try_from(length).unwrap_or(i64::MAX));
    let loop_stmt = ctx.builder.for_range(&index, start, end, vec![outer_if]);
    let tail_ident = ctx.builder.ident(&ok_name);
    let tail = ctx.builder.expr_stmt(tail_ident);
    Some(
        ctx.builder
            .block_expr(vec![left_init, right_init, ok_init, loop_stmt, tail]),
    )
}
