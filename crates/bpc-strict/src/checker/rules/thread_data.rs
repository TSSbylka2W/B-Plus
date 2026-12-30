use super::extended::Context;
use super::extended::walk;
use super::thread_data_scan::step_violation;
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{
    Expr, ExprKind, FunctionItem, ItemKind, Program, StmtKind, TypeExpr, UnaryOp,
};
use bpc_typecheck::Ty;
use std::collections::BTreeSet;

fn mutable_shared(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Paren(inner) | ExprKind::Try(inner) => mutable_shared(inner),
        ExprKind::Cast { operand, .. } => mutable_shared(operand),
        ExprKind::Unary {
            op: UnaryOp::MutableReference,
            ..
        } => true,
        _ => false,
    }
}

fn typed_mutable(ctx: &Context<'_>, expr: &Expr) -> bool {
    if mutable_shared(expr) {
        return true;
    }
    let mut current = expr;
    loop {
        if matches!(ctx.expr_ty(current), Ty::MutRef(_)) {
            return true;
        }
        match &current.kind {
            ExprKind::Cast { operand, .. } | ExprKind::Paren(operand) | ExprKind::Try(operand) => {
                current = operand;
            }
            _ => return false,
        }
    }
}

fn strip(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Paren(inner) | ExprKind::Try(inner) => strip(inner),
        _ => expr,
    }
}

fn argument_index(call: &Expr, args: &[Expr], name: &str, position: usize) -> Option<usize> {
    if let Some(names) = &call.named_arguments {
        if let Some(index) = names
            .iter()
            .position(|candidate| candidate.as_deref() == Some(name))
        {
            return (index < args.len()).then_some(index);
        }
        if names.iter().any(Option::is_some) {
            return None;
        }
    }
    (position < args.len()).then_some(position)
}

fn function_by_name<'a>(program: &'a Program, name: &str) -> Option<&'a FunctionItem> {
    program.items().iter().find_map(|item| match &item.kind {
        ItemKind::Function(function) if function.name == name => Some(function),
        _ => None,
    })
}

fn global_names(program: &Program) -> BTreeSet<String> {
    program
        .items()
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Global(statement) => match &statement.kind {
                StmtKind::Let(binding) => Some(binding.name.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn report(
    ctx: &Context<'_>,
    out: &mut Vec<Diagnostic>,
    message: String,
    span: bpc_diagnostics::ByteSpan,
    help: &str,
) {
    ctx.report(out, "E0584", message, span, help);
}

fn check_shared_mutability(ctx: &Context<'_>, shared: &Expr, out: &mut Vec<Diagnostic>) -> bool {
    if !typed_mutable(ctx, shared) {
        return false;
    }
    report(
        ctx,
        out,
        "parallel_batch shared data must be immutable; pass a shared `&T` borrow, not `&mut`"
            .to_owned(),
        shared.span,
        "share only read-only data (`shared: (&database) as i64`) and keep per-worker mutable state in `scratch_bytes`/`scratch`",
    );
    true
}

fn check_step_shared_type(
    ctx: &Context<'_>,
    function: &FunctionItem,
    shared_span: bpc_diagnostics::ByteSpan,
    out: &mut Vec<Diagnostic>,
) -> bool {
    let Some(shared_param) = function.params.get(1) else {
        return false;
    };
    if !matches!(shared_param.ty, TypeExpr::MutableReference(_)) {
        return false;
    }
    report(
        ctx,
        out,
        format!(
            "parallel_batch step `{}` must take shared data as an immutable reference, not `&mut`",
            function.name
        ),
        shared_span,
        "change the shared parameter to `&T` and write only to the per-worker `&mut Scratch` parameter",
    );
    true
}

fn check_call(
    ctx: &Context<'_>,
    call: &Expr,
    args: &[Expr],
    globals: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    let Some(shared_index) = argument_index(call, args, "shared", 2) else {
        return;
    };
    let Some(step_index) = argument_index(call, args, "step", 4) else {
        return;
    };
    let shared = &args[shared_index];
    if check_shared_mutability(ctx, shared, out) {
        return;
    }
    let ExprKind::Identifier(step_name) = &strip(&args[step_index]).kind else {
        return;
    };
    let Some(function) = function_by_name(ctx.program, step_name) else {
        return;
    };
    if check_step_shared_type(ctx, function, shared.span, out) {
        return;
    }
    let Some(shared_param) = function.params.get(1) else {
        return;
    };
    let Some(span) = step_violation(function, &shared_param.name, globals, ctx.program) else {
        return;
    };
    report(
        ctx,
        out,
        format!(
            "parallel_batch step `{}` mutates shared data; shared state must be read-only and scratch isolated per worker",
            function.name
        ),
        span,
        "read shared data through `&T`, keep mutations in the per-worker `&mut Scratch` parameter, and do not write globals",
    );
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let globals = global_names(ctx.program);
    for item in ctx.program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        walk::visit_block(&function.body, &mut |expr| {
            let ExprKind::Call { callee, args } = &expr.kind else {
                return;
            };
            if let ExprKind::Identifier(name) = &callee.kind
                && name == "parallel_batch"
            {
                check_call(ctx, expr, args, &globals, out);
            }
        });
    }
}
