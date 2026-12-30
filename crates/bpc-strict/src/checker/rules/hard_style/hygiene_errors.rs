use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{Block, Expr, ExprKind, Literal, StmtKind, UnaryOp};

fn is_error_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("err")
        || lower.contains("status")
        || lower.contains("code")
        || lower.contains("fail")
        || lower == "rc"
}

fn condition_mentions_error(expr: &Expr) -> bool {
    let mut found = false;
    walk::visit_expr(expr, &mut |inner| match &inner.kind {
        ExprKind::Identifier(name) | ExprKind::Member { name, .. } if is_error_name(name) => {
            found = true;
        }
        _ => {}
    });
    found
}

fn stub_literal(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Paren(inner) => stub_literal(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => matches!(&operand.kind, ExprKind::Literal(Literal::Int(text))
            if crate::literal::parse_integer(text) == Some(0)),
        ExprKind::Literal(Literal::Int(text)) => crate::literal::parse_integer(text) == Some(0),
        ExprKind::Literal(Literal::String(text)) => text.is_empty(),
        ExprKind::Literal(Literal::Bool(value)) => !value,
        ExprKind::Cast { operand, .. } => stub_literal(operand),
        _ => false,
    }
}

fn stub_return(span: ByteSpan, expr: &Expr) -> Option<ByteSpan> {
    match &expr.kind {
        ExprKind::Return(Some(value)) if stub_literal(value) => Some(span),
        ExprKind::Block(block) => stub_in_block(block),
        ExprKind::If {
            then_branch,
            else_branch,
            ..
        } => stub_in_block(then_branch).or_else(|| {
            else_branch
                .as_deref()
                .and_then(|branch| stub_return(branch.span, branch))
        }),
        _ => None,
    }
}

fn stub_in_block(block: &Block) -> Option<ByteSpan> {
    for statement in &block.statements {
        if let StmtKind::Expr(expr) = &statement.kind
            && let Some(span) = stub_return(statement.span, expr)
        {
            return Some(span);
        }
    }
    let last = block.statements.last()?;
    if let StmtKind::Expr(expr) = &last.kind
        && !matches!(expr.kind, ExprKind::Return(_))
        && stub_literal(expr)
    {
        return Some(last.span);
    }
    None
}

fn report(ctx: &Context<'_>, span: ByteSpan, out: &mut Vec<Diagnostic>) {
    push(
        ctx,
        out,
        "E0549",
        "error branch returns a silent stub literal (0, \"\", or false)".to_owned(),
        span,
        "propagate the error explicitly through a status/error result instead of returning a success stub",
    );
}

fn check_if(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    let ExprKind::If {
        condition,
        then_branch,
        else_branch,
    } = &expr.kind
    else {
        return;
    };
    if !condition_mentions_error(condition) {
        return;
    }
    if let Some(span) = stub_in_block(then_branch) {
        report(ctx, span, out);
    }
    if let Some(branch) = else_branch
        && let Some(span) = stub_return(branch.span, branch)
    {
        report(ctx, span, out);
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _span| {
        walk::visit_block(&function.body, &mut |expr| {
            check_if(ctx, expr, out);
        });
    });
}
