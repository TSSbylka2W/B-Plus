use super::super::extended::walk;
use super::{Context, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, Literal, Stmt, StmtKind, UnaryOp};

fn strip(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Paren(inner) => strip(inner),
        _ => expr,
    }
}

pub(super) fn csprng_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("csprng")
        || lower.starts_with("random_")
        || lower.contains("_nonce_")
        || lower.starts_with("nonce_")
}

pub(super) fn csprng_call(expr: &Expr) -> Option<&str> {
    let ExprKind::Call { callee, .. } = &strip(expr).kind else {
        return None;
    };
    match &strip(callee).kind {
        ExprKind::Identifier(name) if csprng_name(name) => Some(name.as_str()),
        _ => None,
    }
}

pub(super) fn has_csprng_call(expr: &Expr) -> bool {
    let mut found = false;
    walk::visit_expr(expr, &mut |item| {
        found = found || csprng_call(item).is_some();
    });
    found
}

fn mentions(expr: &Expr, name: &str) -> bool {
    let mut found = false;
    walk::visit_expr(expr, &mut |item| {
        if let ExprKind::Identifier(identifier) = &item.kind
            && identifier == name
        {
            found = true;
        }
    });
    found
}

fn empty_or_error(expr: &Expr) -> bool {
    let expr = strip(expr);
    match &expr.kind {
        ExprKind::Literal(Literal::String(text) | Literal::ByteString(text)) => text.is_empty(),
        ExprKind::Literal(Literal::Int(text)) => text == "0" || text == "-1",
        ExprKind::Literal(Literal::Bool(value)) => !value,
        ExprKind::Literal(Literal::Null) => true,
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => empty_or_error(operand),
        ExprKind::Identifier(name) => {
            let lower = name.to_ascii_lowercase();
            lower.contains("empty") || lower.contains("err") || lower.contains("none")
        }
        ExprKind::Member { name, .. } => name == "None" || name == "Err",
        ExprKind::Call { callee, .. } => match &callee.kind {
            ExprKind::Identifier(name) => {
                let lower = name.to_ascii_lowercase();
                lower.contains("empty") || lower.contains("err") || lower.contains("fail")
            }
            ExprKind::Member { name, .. } => name == "None" || name == "Err",
            _ => false,
        },
        ExprKind::StructLiteral { name, fields } => {
            let lower = name.to_ascii_lowercase();
            lower.contains("err")
                || fields.iter().any(|field| {
                    field.name == "ok"
                        && matches!(&field.value.kind, ExprKind::Literal(Literal::Bool(false)))
                })
        }
        _ => false,
    }
}

fn immediate_exit(block: &Block) -> bool {
    let Some(first) = block.statements.first() else {
        return false;
    };
    match &first.kind {
        StmtKind::Expr(expr) => match &expr.kind {
            ExprKind::Return(None) => true,
            ExprKind::Return(Some(value)) => empty_or_error(value),
            _ => false,
        },
        _ => false,
    }
}

fn guard_returns(condition: &Expr, then_branch: &Block, else_branch: Option<&Expr>) -> bool {
    let _ = condition;
    if immediate_exit(then_branch) {
        return true;
    }
    match else_branch.map(strip) {
        Some(Expr {
            kind: ExprKind::Block(block),
            ..
        }) => immediate_exit(block),
        _ => false,
    }
}

pub(super) fn report(
    ctx: &Context<'_>,
    out: &mut Vec<Diagnostic>,
    span: bpc_diagnostics::ByteSpan,
    detail: &str,
) {
    push(
        ctx,
        out,
        "E0575",
        format!("CSPRNG failure path is not handled immediately: {detail}"),
        span,
        "on CSPRNG failure return immediately with an empty/error value, for example `if csprng_fill(ptr, 16) != 0 { return \"\" }`; never continue with fallback entropy",
    );
}

pub(super) fn check_nested(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    let mut found = Vec::new();
    walk::visit_expr(expr, &mut |item| {
        if let Some(name) = csprng_call(item) {
            found.push((name.to_owned(), item.span));
        }
    });
    for (name, span) in found {
        report(
            ctx,
            out,
            span,
            &format!(
                "CSPRNG call `{name}` result must be checked against an immediate empty/error return"
            ),
        );
    }
}

pub(super) fn check_guard(
    ctx: &Context<'_>,
    condition: &Expr,
    then_branch: &Block,
    else_branch: Option<&Expr>,
    out: &mut Vec<Diagnostic>,
) {
    if !guard_returns(condition, then_branch, else_branch) {
        report(
            ctx,
            out,
            condition.span,
            "the failure branch must return an empty/error value immediately",
        );
    }
}

fn as_if(statement: &Stmt) -> Option<(&Expr, &Block, Option<&Expr>)> {
    let StmtKind::Expr(expr) = &statement.kind else {
        return None;
    };
    match &expr.kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => Some((condition, then_branch, else_branch.as_deref())),
        _ => None,
    }
}

pub(super) fn guard_follows(
    ctx: &Context<'_>,
    block: &Block,
    index: usize,
    target: &str,
    out: &mut Vec<Diagnostic>,
) -> bool {
    let Some(next) = block.statements.get(index + 1) else {
        return false;
    };
    let Some((condition, then_branch, else_branch)) = as_if(next) else {
        return false;
    };
    if !mentions(condition, target) {
        return false;
    }
    check_guard(ctx, condition, then_branch, else_branch, out);
    true
}
