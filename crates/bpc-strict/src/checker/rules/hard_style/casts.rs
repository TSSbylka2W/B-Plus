use super::super::extended::walk;
use super::{Context, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Expr, ExprKind, ItemKind, Literal, UnaryOp};
use bpc_typecheck::{IntKind, Ty};

fn integer_literal(expr: &Expr) -> Option<(i128, bool)> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => crate::literal::parse_integer(text)
            .and_then(|value| i128::try_from(value).ok())
            .map(|value| (value, false)),
        ExprKind::Paren(inner) => integer_literal(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => integer_literal(operand).and_then(|(value, negative)| {
            (!negative)
                .then(|| value.checked_neg().map(|neg| (neg, true)))
                .flatten()
        }),
        _ => None,
    }
}

fn fits_integer(expr: &Expr, kind: IntKind) -> bool {
    let Some((value, negative)) = integer_literal(expr) else {
        return false;
    };
    let limit = crate::literal::integer_limit(kind, negative);
    let magnitude = value.unsigned_abs();
    if kind.is_signed() {
        magnitude <= limit
    } else {
        !negative && magnitude <= limit
    }
}

fn is_pointer(ty: &Ty) -> bool {
    matches!(ty, Ty::Ptr(_) | Ty::Null)
}

fn reference_operand(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Unary {
            op: UnaryOp::Reference | UnaryOp::MutableReference,
            ..
        } => true,
        ExprKind::Paren(inner) => reference_operand(inner),
        _ => false,
    }
}

fn ffi_file(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    ["cuda", "vulkan", "ffi", "mmio", "syscall"]
        .iter()
        .any(|marker| lower.contains(marker))
}

fn check_cast(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    let ExprKind::Cast { operand, .. } = &expr.kind else {
        return;
    };
    let source_file = ctx.program.file_for_span(expr.span).unwrap_or(ctx.file);
    if ffi_file(source_file) {
        return;
    }
    let mut inner = operand.as_ref();
    while let ExprKind::Paren(wrapped) = &inner.kind {
        inner = wrapped;
    }
    if matches!(inner.kind, ExprKind::Cast { .. }) {
        push(
            ctx,
            out,
            "E0533",
            "chained cast detected: multi-step type laundering is forbidden".to_owned(),
            expr.span,
            "convert once through a checked, range-proven cast or use explicit byte conversion helpers",
        );
        return;
    }
    let target = ctx.expr_ty(expr);
    let source = ctx.expr_ty(operand);
    if matches!(target, Ty::Any) || matches!(source, Ty::Any) {
        push(
            ctx,
            out,
            "E0533",
            "cast through `any` erases the type and is forbidden".to_owned(),
            expr.span,
            "keep the concrete type or use a typed tagged union instead of `any`",
        );
        return;
    }
    if is_pointer(&target) || is_pointer(&source) {
        if matches!(target, Ty::Ptr(_)) && reference_operand(operand) {
            return;
        }
        if is_pointer(&target) || is_pointer(&source) {
            push(
                ctx,
                out,
                "E0533",
                "cast between a pointer and a non-address value outside FFI is forbidden"
                    .to_owned(),
                expr.span,
                "take a real address with `&mut owner as *View`; numeric-to-pointer casts belong only to FFI modules",
            );
            return;
        }
    }
    if let (Ty::Int(dst), Ty::Int(src)) = (&target, &source)
        && dst.bits() < src.bits()
        && !fits_integer(operand, *dst)
    {
        push(
            ctx,
            out,
            "E0533",
            format!(
                "narrowing cast {} -> {} has no proven static range",
                src.name(),
                dst.name()
            ),
            expr.span,
            "narrow only after proving the value fits a static range such as `i64[0..MAX]`, or cast a fitting literal",
        );
        return;
    }
    if let (Ty::Int(dst), Ty::F32 | Ty::F64) = (&target, &source)
        && !fits_integer(operand, *dst)
    {
        push(
            ctx,
            out,
            "E0533",
            format!(
                "float-to-integer cast to {} without range proof is forbidden",
                dst.name()
            ),
            expr.span,
            "check the bounds explicitly with `when` before converting a float to an integer",
        );
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        if let ItemKind::Function(function) = &item.kind {
            walk::visit_block(&function.body, &mut |expr| check_cast(ctx, expr, out));
        }
    }
    for test in ctx.program.tests() {
        walk::visit_block(&test.body, &mut |expr| check_cast(ctx, expr, out));
    }
}
