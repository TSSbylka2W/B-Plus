use super::super::extended::walk;
use super::{Context, push_with_fix};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, ItemKind, Literal, UnaryOp};

const MIN_BLOAT_BYTES: i128 = 4096;
const ALLOC_CALLS: [&str; 2] = ["mem_alloc", "mem_alloc_zeroed"];

fn literal_value(expr: &Expr) -> Option<i128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => {
            crate::literal::parse_integer(text).and_then(|value| i128::try_from(value).ok())
        }
        ExprKind::Paren(inner) => literal_value(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => literal_value(operand).and_then(i128::checked_neg),
        ExprKind::Binary { op, left, right } => {
            let left = literal_value(left)?;
            let right = literal_value(right)?;
            match op {
                BinaryOp::Add => left.checked_add(right),
                BinaryOp::Subtract => left.checked_sub(right),
                BinaryOp::Multiply => left.checked_mul(right),
                BinaryOp::Divide => (right != 0).then(|| left.checked_div(right)).flatten(),
                BinaryOp::ShiftLeft => u32::try_from(right)
                    .ok()
                    .and_then(|shift| left.checked_shl(shift)),
                _ => None,
            }
        }
        _ => None,
    }
}

fn check_call(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    let ExprKind::Call { callee, args } = &expr.kind else {
        return;
    };
    let ExprKind::Identifier(name) = &callee.kind else {
        return;
    };
    if !ALLOC_CALLS.contains(&name.as_str()) {
        return;
    }
    let Some(Some(bytes)) = args.first().map(literal_value) else {
        return;
    };
    if bytes < MIN_BLOAT_BYTES {
        return;
    }
    push_with_fix(
        ctx,
        out,
        "E0530",
        format!("allocation `{name}({bytes})` is a magic bloat constant without a size formula"),
        expr.span,
        "derive the byte count from element count and type size, for example `count * sizeof(i64)` or a named `const` dimension",
        (
            "replace magic allocation with a computed size formula",
            &format!("{name}(sizeof(i64))"),
        ),
    );
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        walk::visit_block(&function.body, &mut |expr| check_call(ctx, expr, out));
    }
    for test in ctx.program.tests() {
        walk::visit_block(&test.body, &mut |expr| check_call(ctx, expr, out));
    }
}
