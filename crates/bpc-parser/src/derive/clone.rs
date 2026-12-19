use super::Context;
use super::types::{Derive, Leaf, TypeBody, TypeDef, classify};
use crate::ast::{Expr, ExprKind, MatchArm, Pattern, Stmt, TypeExpr};

pub(super) fn helper(ctx: &mut Context<'_>, def: &TypeDef) -> Option<Vec<Stmt>> {
    let value = ctx.builder.ident("x");
    let cloned = clone_body(ctx, def, value)?;
    Some(vec![ctx.builder.return_stmt(cloned)])
}

fn clone_body(ctx: &mut Context<'_>, def: &TypeDef, value: Expr) -> Option<Expr> {
    match &def.body {
        TypeBody::Struct(fields) => {
            if fields.is_empty() {
                return Some(value);
            }
            let mut names = Vec::with_capacity(fields.len());
            let mut values = Vec::with_capacity(fields.len());
            for field in fields {
                let member = ctx.builder.member(value.clone(), &field.name);
                let cloned = clone_value(ctx, member, &field.ty)?;
                names.push(field.name.clone());
                values.push(cloned);
            }
            let pairs: Vec<(&str, Expr)> = names.iter().map(String::as_str).zip(values).collect();
            Some(ctx.builder.struct_literal(&def.name, pairs))
        }
        TypeBody::Enum(variants) => {
            if variants.is_empty() {
                return Some(value);
            }
            let mut arms = Vec::with_capacity(variants.len());
            for variant in variants {
                let (pattern, body) = if variant.fields.is_empty() {
                    let pattern = Pattern::Path(vec![def.name.clone(), variant.name.clone()]);
                    let body = ctx.builder.enum_value(&def.name, &variant.name, Vec::new());
                    (pattern, body)
                } else {
                    let mut bindings = Vec::with_capacity(variant.fields.len());
                    let mut args = Vec::with_capacity(variant.fields.len());
                    for (index, ty) in variant.fields.iter().enumerate() {
                        let name = format!("__bpc_arg_{index}");
                        let ident = ctx.builder.ident(&name);
                        let cloned = clone_value(ctx, ident, ty)?;
                        bindings.push(Pattern::Identifier(name));
                        args.push(cloned);
                    }
                    let pattern = Pattern::Variant {
                        path: vec![def.name.clone(), variant.name.clone()],
                        fields: bindings,
                    };
                    let body = ctx.builder.enum_value(&def.name, &variant.name, args);
                    (pattern, body)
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
                scrutinee: Box::new(value),
                arms,
            }))
        }
    }
}

fn clone_value(ctx: &mut Context<'_>, value: Expr, ty: &TypeExpr) -> Option<Expr> {
    let Some(leaf) = classify(ty) else {
        let _ = ctx.unsupported(ty, Derive::Clone);
        return None;
    };
    match leaf {
        Leaf::Int | Leaf::Bool | Leaf::Float => Some(value),
        Leaf::String => {
            let empty = ctx.builder.string("");
            Some(ctx.builder.string_concat(value, empty))
        }
        Leaf::Array { length, element } => clone_array(ctx, value, length, element),
        Leaf::Named(name) => {
            let helper = ctx.helper_for(name, Derive::Clone)?;
            Some(ctx.builder.call_name(&helper, vec![value]))
        }
    }
}

fn clone_array(
    ctx: &mut Context<'_>,
    value: Expr,
    length: u64,
    element: &TypeExpr,
) -> Option<Expr> {
    if length == 0 {
        return Some(value);
    }
    let src = ctx.temp("clone_src");
    let dst = ctx.temp("clone_dst");
    let index = ctx.temp("clone_i");
    let array_ty = TypeExpr::Array {
        length: Some(length.to_string()),
        element: Box::new(element.clone()),
    };
    let src_init = ctx.builder.let_var(&src, array_ty.clone(), Some(value));
    let src_start = ctx.builder.ident(&src);
    let dst_init = ctx.builder.let_var(&dst, array_ty, Some(src_start));
    let src_object = ctx.builder.ident(&src);
    let src_index_expr = ctx.builder.ident(&index);
    let src_index = ctx.builder.index(src_object, src_index_expr);
    let cloned = clone_value(ctx, src_index, element)?;
    let dst_object = ctx.builder.ident(&dst);
    let dst_index_expr = ctx.builder.ident(&index);
    let dst_index = ctx.builder.index(dst_object, dst_index_expr);
    let assign = ctx.builder.assign_stmt(dst_index, cloned);
    let start = ctx.builder.int(0);
    let end = ctx.builder.int(i64::try_from(length).unwrap_or(i64::MAX));
    let loop_stmt = ctx.builder.for_range(&index, start, end, vec![assign]);
    let tail_ident = ctx.builder.ident(&dst);
    let tail = ctx.builder.expr_stmt(tail_ident);
    Some(
        ctx.builder
            .block_expr(vec![src_init, dst_init, loop_stmt, tail]),
    )
}
