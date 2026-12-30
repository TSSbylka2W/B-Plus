use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Block, Expr, ExprKind, FunctionItem, Literal, TypeExpr, UnaryOp};

fn strip(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Paren(inner) => strip(inner),
        _ => expr,
    }
}

fn identifier(expr: &Expr) -> Option<&str> {
    match &strip(expr).kind {
        ExprKind::Identifier(name) => Some(name.as_str()),
        _ => None,
    }
}

fn int_literal(expr: &Expr) -> Option<i128> {
    match &strip(expr).kind {
        ExprKind::Literal(Literal::Int(text)) => text.replace('_', "").parse::<i128>().ok(),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => int_literal(operand).and_then(i128::checked_neg),
        _ => None,
    }
}

fn is_null_literal(expr: &Expr) -> bool {
    match &strip(expr).kind {
        ExprKind::Literal(Literal::Null) => true,
        ExprKind::Literal(Literal::Int(text)) => text == "0",
        ExprKind::Identifier(name) => name == "null" || name == "nullptr",
        _ => false,
    }
}

fn len_guard(expr: &Expr, name: &str) -> bool {
    let ExprKind::Binary { op, left, right } = &strip(expr).kind else {
        return false;
    };
    identifier(left) == Some(name)
        && int_literal(right).is_some_and(|value| match op {
            BinaryOp::LessEqual => value <= 0,
            BinaryOp::Less => value <= 1,
            BinaryOp::Equal => value == 0,
            _ => false,
        })
}

fn null_guard(expr: &Expr, name: &str) -> bool {
    let ExprKind::Binary { op, left, right } = &strip(expr).kind else {
        return false;
    };
    *op == BinaryOp::Equal
        && ((identifier(left) == Some(name) && is_null_literal(right))
            || (identifier(right) == Some(name) && is_null_literal(left)))
}

fn branches(expr: &Expr) -> Vec<&Expr> {
    match &strip(expr).kind {
        ExprKind::Binary {
            op: BinaryOp::LogicalOr,
            left,
            right,
        } => {
            let mut out = branches(left);
            out.extend(branches(right));
            out
        }
        _ => vec![strip(expr)],
    }
}

fn condition_validates(condition: &Expr, ptr: &str, len: &str) -> bool {
    let parts = branches(condition);
    let len_ok = parts.iter().any(|part| len_guard(part, len));
    let ptr_ok = parts.iter().any(|part| null_guard(part, ptr));
    len_ok && ptr_ok
}

fn block_returns(block: &Block) -> bool {
    block.statements.iter().any(|statement| {
        matches!(
            &statement.kind,
            bpc_parser::ast::StmtKind::Expr(expr) if matches!(expr.kind, ExprKind::Return(_))
        )
    })
}

fn has_guard(block: &Block, ptr: &str, len: &str) -> bool {
    let mut found = false;
    walk::visit_block(block, &mut |expr| {
        if let ExprKind::If {
            condition,
            then_branch,
            ..
        } = &expr.kind
            && condition_validates(condition, ptr, len)
            && block_returns(then_branch)
        {
            found = true;
        }
    });
    found
}

fn find_pair(function: &FunctionItem) -> Option<(String, String)> {
    let mut ptr_name = None;
    let mut len_name = None;
    for param in &function.params {
        if matches!(param.ty, TypeExpr::Pointer(_)) {
            ptr_name = Some(param.name.clone());
        } else if matches!(&param.ty, TypeExpr::Named(name) if name == "i64") {
            let lower = param.name.to_ascii_lowercase();
            if lower.contains("len") || lower.contains("size") || lower.contains("count") {
                len_name = Some(param.name.clone());
            }
        }
    }
    ptr_name.zip(len_name)
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, span| {
        let is_constructor = function.name.ends_with("_new")
            || function.name.ends_with("_iter")
            || function.name.ends_with("_view");
        if !is_constructor {
            return;
        }
        let Some(pair) = find_pair(function) else {
            return;
        };
        if has_guard(&function.body, &pair.0, &pair.1) {
            return;
        }
        let help = format!(
            "start with `if {} <= 0 || {} == null {{ return <empty safe value> }}` before constructing the view/iterator",
            pair.1, pair.0
        );
        push(
            ctx,
            out,
            "E0579",
            format!(
                "constructor `{}` takes pointer `{}` and length `{}` but does not validate `len <= 0 || ptr == null` before storing them",
                function.name, pair.0, pair.1
            ),
            span,
            &help,
        );
    });
}
