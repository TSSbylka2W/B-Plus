use super::{Context, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{FunctionItem, ItemKind, TypeExpr};
use bpc_resolver::DefKind;
use bpc_typecheck::Ty;

const MAX_BY_VALUE: u64 = 32;

fn named_size(ctx: &Context<'_>, name: &str) -> Option<u64> {
    let def = ctx
        .resolution
        .defs_named(name)
        .find(|def| def.kind() == DefKind::StructType)?;
    ctx.checked
        .layouts()
        .struct_layout(def.id())
        .map(|layout| layout.size)
}

fn type_size(ctx: &Context<'_>, ty: &TypeExpr) -> Option<u64> {
    match ty {
        TypeExpr::Named(name) => match name.as_str() {
            "i8" | "u8" | "bool" => Some(1),
            "i16" | "u16" => Some(2),
            "i32" | "u32" | "f32" => Some(4),
            "i64" | "u64" | "f64" | "usize" | "string" => Some(8),
            _ => named_size(ctx, name),
        },
        TypeExpr::Array { length, element } => {
            let count = length.as_deref()?.parse::<u64>().ok()?;
            let element = type_size(ctx, element)?;
            count.checked_mul(element)
        }
        TypeExpr::Range { base, .. } => type_size(ctx, &TypeExpr::Named(base.clone())),
        TypeExpr::Reference(_)
        | TypeExpr::MutableReference(_)
        | TypeExpr::Plastic(_)
        | TypeExpr::Pointer(_)
        | TypeExpr::Function { .. } => None,
    }
}

fn check_function(ctx: &Context<'_>, function: &FunctionItem, out: &mut Vec<Diagnostic>) {
    if function.name == "main" {
        return;
    }
    for param in &function.params {
        let Some(size) = type_size(ctx, &param.ty) else {
            continue;
        };
        if size <= MAX_BY_VALUE {
            continue;
        }
        let aggregate = matches!(
            param.ty,
            TypeExpr::Named(_) | TypeExpr::Array { .. } | TypeExpr::Range { .. }
        );
        let ty = match &param.ty {
            TypeExpr::Range { base, .. } => ctx
                .resolution
                .defs_named(base)
                .find(|def| def.kind() == DefKind::StructType)
                .map(|def| Ty::Named(def.id())),
            TypeExpr::Named(name) => ctx
                .resolution
                .defs_named(name)
                .find(|def| def.kind() == DefKind::StructType)
                .map(|def| Ty::Named(def.id())),
            _ => None,
        };
        let is_aggregate = aggregate
            && (matches!(param.ty, TypeExpr::Array { .. } | TypeExpr::Range { .. })
                || ty
                    .as_ref()
                    .is_some_and(|ty| ctx.checked.layouts().is_aggregate(ty))
                || named_size(ctx, &param.ty.render()).is_some());
        if !is_aggregate {
            continue;
        }
        push(
            ctx,
            out,
            "E0537",
            format!(
                "parameter `{}` of `{}` copies a {size}-byte value; pass a view, slice, or reference instead",
                param.name, function.name
            ),
            function_param_span(function),
            "pass `&T`, `&mut T`, or a `view` slice so the callee borrows the data without copying",
        );
    }
}

fn function_param_span(function: &FunctionItem) -> bpc_diagnostics::ByteSpan {
    function.body.span
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        if let ItemKind::Function(function) = &item.kind {
            check_function(ctx, function, out);
        }
    }
}
