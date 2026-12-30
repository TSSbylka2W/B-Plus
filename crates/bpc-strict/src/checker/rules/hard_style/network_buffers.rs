use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Block, Expr, ExprKind, Literal, UnaryOp};
use std::collections::BTreeSet;

fn callee_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) | ExprKind::Member { name, .. } => Some(name),
        _ => None,
    }
}

fn is_io_call(name: &str) -> bool {
    matches!(
        name,
        "net_send" | "net_recv" | "net_udp_send_to" | "net_udp_recv_from"
    ) || name.starts_with("raw_net_")
        || name.starts_with("io_uring_")
        || name.starts_with("rio_")
}

fn integer_literal(expr: &Expr) -> Option<u128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => crate::literal::parse_integer(text),
        ExprKind::Paren(inner) => integer_literal(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => integer_literal(operand).map(|value| (!value).wrapping_neg()),
        _ => None,
    }
}

fn is_zero(expr: &Expr) -> bool {
    integer_literal(expr) == Some(0)
}

fn root_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) | ExprKind::Member { name, .. } => Some(name),
        ExprKind::Paren(inner) => root_name(inner),
        _ => None,
    }
}

fn address_like(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("buf_addr")
        || lower.contains("buffer_addr")
        || lower.contains("bufaddr")
        || lower.contains("address")
        || lower.ends_with("_addr")
        || lower == "addr"
        || lower.contains("pointer")
        || lower.contains("ptr")
        || lower == "buf"
        || lower.contains("buffer")
        || lower == "data"
}

fn comparison_operator(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
    )
}

fn is_validation_call(name: &str) -> bool {
    (name.contains("valid") || name.contains("ready") || name.contains("check"))
        && (name.contains("io") || name.contains("buf") || name.contains("net"))
}

fn collect_validations(block: &Block, out: &mut Vec<u32>) {
    walk::visit_block(block, &mut |expr| match &expr.kind {
        ExprKind::Binary { op, left, right } if comparison_operator(*op) => {
            let left_zero = is_zero(left);
            let right_zero = is_zero(right);
            if !left_zero && !right_zero {
                return;
            }
            let other = if left_zero { right } else { left };
            if root_name(other).is_some_and(address_like) {
                out.push(expr.span.start());
            }
        }
        ExprKind::Call { callee, .. } if callee_name(callee).is_some_and(is_validation_call) => {
            out.push(expr.span.start());
        }
        _ => {}
    });
}

fn named_index(expr: &Expr, keys: &[&str]) -> Option<usize> {
    let arguments = expr.named_arguments.as_ref()?;
    arguments
        .iter()
        .position(|key| key.as_deref().is_some_and(|value| keys.contains(&value)))
}

fn buffer_index(name: &str, expr: &Expr, arg_count: usize) -> Option<usize> {
    if let Some(index) = named_index(expr, &["buffer", "buf", "data"]) {
        return Some(index);
    }
    let index = if name.starts_with("io_uring_") { 2 } else { 1 };
    (index < arg_count).then_some(index)
}

fn length_index(name: &str, expr: &Expr, arg_count: usize) -> Option<usize> {
    if let Some(index) = named_index(expr, &["length", "len"]) {
        return Some(index);
    }
    let index = if name == "net_udp_send_to" || name == "net_udp_recv_from" {
        2
    } else {
        arg_count.checked_sub(1)?
    };
    (index < arg_count).then_some(index)
}

fn check_call(
    ctx: &Context<'_>,
    expr: &Expr,
    callee: &Expr,
    args: &[Expr],
    validations: &[u32],
    reported: &mut BTreeSet<u32>,
    out: &mut Vec<Diagnostic>,
) {
    let Some(name) = callee_name(callee) else {
        return;
    };
    if !is_io_call(name) {
        return;
    }
    let Some(buffer_at) = buffer_index(name, expr, args.len()) else {
        return;
    };
    let Some(length_at) = length_index(name, expr, args.len()) else {
        return;
    };
    if integer_literal(&args[length_at]) == Some(0) {
        return;
    }
    let validated = validations.iter().any(|start| *start < expr.span.start());
    if validated || !reported.insert(expr.span.start()) {
        return;
    }
    push(
        ctx,
        out,
        "E0566",
        format!(
            "call to `{name}` passes a buffer address without a preceding `buf_addr != 0` validation"
        ),
        args[buffer_at].span,
        "validate the buffer descriptor first: `if io.len < 0 || (io.len > 0 && io.buf_addr == 0) { return false }`",
    );
}

fn check_function(ctx: &Context<'_>, body: &Block, out: &mut Vec<Diagnostic>) {
    let mut validations = Vec::new();
    collect_validations(body, &mut validations);
    let mut reported = BTreeSet::new();
    walk::visit_block(body, &mut |expr| {
        if let ExprKind::Call { callee, args } = &expr.kind {
            check_call(ctx, expr, callee, args, &validations, &mut reported, out);
        }
    });
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _span| {
        check_function(ctx, &function.body, out);
    });
    for test in ctx.program.tests() {
        check_function(ctx, &test.body, out);
    }
}
