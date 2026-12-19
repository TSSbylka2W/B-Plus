use super::Context;
use super::types::{Derive, Leaf, TypeBody, TypeDef, classify};
use crate::ast::{BinaryOp, Expr, ExprKind, MatchArm, Pattern, Stmt, TypeExpr};

pub(super) fn helper(ctx: &mut Context<'_>, def: &TypeDef) -> Option<Vec<Stmt>> {
    let value = ctx.builder.ident("x");
    let rendered = debug_body(ctx, def, value)?;
    Some(vec![ctx.builder.return_stmt(rendered)])
}

fn string_type() -> TypeExpr {
    TypeExpr::Named("string".to_owned())
}

fn debug_body(ctx: &mut Context<'_>, def: &TypeDef, value: Expr) -> Option<Expr> {
    match &def.body {
        TypeBody::Struct(fields) => {
            if fields.is_empty() {
                return Some(ctx.builder.string(&def.name));
            }
            let out = ctx.temp("debug_out");
            let prefix = ctx.builder.string(&format!("{} {{ ", def.name));
            let mut statements = vec![ctx.builder.let_var(&out, string_type(), Some(prefix))];
            for (index, field) in fields.iter().enumerate() {
                let mut piece = String::new();
                if index > 0 {
                    piece.push_str(", ");
                }
                piece.push_str(&field.name);
                piece.push_str(": ");
                let literal = ctx.builder.string(&piece);
                let current = ctx.builder.ident(&out);
                let joined = ctx.builder.string_concat(current, literal);
                let target = ctx.builder.ident(&out);
                statements.push(ctx.builder.assign_stmt(target, joined));
                let member = ctx.builder.member(value.clone(), &field.name);
                let rendered = debug_value(ctx, member, &field.ty)?;
                let current = ctx.builder.ident(&out);
                let joined = ctx.builder.string_concat(current, rendered);
                let target = ctx.builder.ident(&out);
                statements.push(ctx.builder.assign_stmt(target, joined));
            }
            let current = ctx.builder.ident(&out);
            let close = ctx.builder.string(" }");
            let tail = ctx.builder.string_concat(current, close);
            statements.push(ctx.builder.expr_stmt(tail));
            Some(ctx.builder.block_expr(statements))
        }
        TypeBody::Enum(variants) => {
            if variants.is_empty() {
                return Some(ctx.builder.string(&def.name));
            }
            let mut arms = Vec::with_capacity(variants.len());
            for variant in variants {
                let (pattern, body) = if variant.fields.is_empty() {
                    let pattern = Pattern::Path(vec![def.name.clone(), variant.name.clone()]);
                    let text = format!("{}.{}", def.name, variant.name);
                    let body = ctx.builder.string(&text);
                    (pattern, body)
                } else {
                    let mut bindings = Vec::with_capacity(variant.fields.len());
                    let out = ctx.temp("debug_out");
                    let prefix_text = format!("{}.{}(", def.name, variant.name);
                    let prefix = ctx.builder.string(&prefix_text);
                    let mut statements =
                        vec![ctx.builder.let_var(&out, string_type(), Some(prefix))];
                    for (index, ty) in variant.fields.iter().enumerate() {
                        bindings.push(Pattern::Identifier(format!("__bpc_arg_{index}")));
                        if index > 0 {
                            let separator = ctx.builder.string(", ");
                            let current = ctx.builder.ident(&out);
                            let joined = ctx.builder.string_concat(current, separator);
                            let target = ctx.builder.ident(&out);
                            statements.push(ctx.builder.assign_stmt(target, joined));
                        }
                        let ident = ctx.builder.ident(&format!("__bpc_arg_{index}"));
                        let rendered = debug_value(ctx, ident, ty)?;
                        let current = ctx.builder.ident(&out);
                        let joined = ctx.builder.string_concat(current, rendered);
                        let target = ctx.builder.ident(&out);
                        statements.push(ctx.builder.assign_stmt(target, joined));
                    }
                    let current = ctx.builder.ident(&out);
                    let close = ctx.builder.string(")");
                    let tail = ctx.builder.string_concat(current, close);
                    statements.push(ctx.builder.expr_stmt(tail));
                    let body = ctx.builder.block_expr(statements);
                    let pattern = Pattern::Variant {
                        path: vec![def.name.clone(), variant.name.clone()],
                        fields: bindings,
                    };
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

fn debug_value(ctx: &mut Context<'_>, value: Expr, ty: &TypeExpr) -> Option<Expr> {
    let Some(leaf) = classify(ty) else {
        let _ = ctx.unsupported(ty, Derive::Debug);
        return None;
    };
    match leaf {
        Leaf::Int => {
            let cast = ctx.builder.cast(value, TypeExpr::Named("i64".to_owned()));
            Some(ctx.builder.call_name("i64_to_string", vec![cast]))
        }
        Leaf::Bool => {
            let yes = ctx.builder.string("true");
            let no = ctx.builder.string("false");
            Some(ctx.builder.if_expr(value, yes, no))
        }
        Leaf::String => {
            let open = ctx.builder.string("\"");
            let left = ctx.builder.string_concat(open, value);
            let close = ctx.builder.string("\"");
            Some(ctx.builder.string_concat(left, close))
        }
        Leaf::Float => {
            let _ = ctx.unsupported(ty, Derive::Debug);
            None
        }
        Leaf::Array { length, element } => debug_array(ctx, value, length, element),
        Leaf::Named(name) => {
            let helper = ctx.helper_for(name, Derive::Debug)?;
            Some(ctx.builder.call_name(&helper, vec![value]))
        }
    }
}

fn debug_array(
    ctx: &mut Context<'_>,
    value: Expr,
    length: u64,
    element: &TypeExpr,
) -> Option<Expr> {
    if length == 0 {
        return Some(ctx.builder.string("[]"));
    }
    let src = ctx.temp("debug_src");
    let out = ctx.temp("debug_out");
    let index = ctx.temp("debug_i");
    let array_ty = TypeExpr::Array {
        length: Some(length.to_string()),
        element: Box::new(element.clone()),
    };
    let src_init = ctx.builder.let_var(&src, array_ty, Some(value));
    let open = ctx.builder.string("[");
    let out_init = ctx.builder.let_var(&out, string_type(), Some(open));
    let condition = {
        let index_ident = ctx.builder.ident(&index);
        let zero = ctx.builder.int(0);
        ctx.builder.binary(BinaryOp::Greater, index_ident, zero)
    };
    let separator = ctx.builder.string(", ");
    let current = ctx.builder.ident(&out);
    let joined = ctx.builder.string_concat(current, separator);
    let target = ctx.builder.ident(&out);
    let separator_update = ctx.builder.assign_stmt(target, joined);
    let separator_if = ctx.builder.if_stmt(condition, vec![separator_update]);
    let src_object = ctx.builder.ident(&src);
    let src_index = ctx.builder.ident(&index);
    let item = ctx.builder.index(src_object, src_index);
    let rendered = debug_value(ctx, item, element)?;
    let current = ctx.builder.ident(&out);
    let joined = ctx.builder.string_concat(current, rendered);
    let target = ctx.builder.ident(&out);
    let update = ctx.builder.assign_stmt(target, joined);
    let start = ctx.builder.int(0);
    let end = ctx.builder.int(i64::try_from(length).unwrap_or(i64::MAX));
    let loop_stmt = ctx
        .builder
        .for_range(&index, start, end, vec![separator_if, update]);
    let current = ctx.builder.ident(&out);
    let close = ctx.builder.string("]");
    let tail = ctx.builder.string_concat(current, close);
    let tail_stmt = ctx.builder.expr_stmt(tail);
    Some(
        ctx.builder
            .block_expr(vec![src_init, out_init, loop_stmt, tail_stmt]),
    )
}
