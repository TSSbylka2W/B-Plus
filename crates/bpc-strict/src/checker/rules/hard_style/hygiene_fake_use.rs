use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Block, Expr, ExprKind, Literal, Stmt, StmtKind, UnaryOp};
use std::collections::BTreeSet;

fn integer_literal(expr: &Expr) -> Option<i128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => {
            crate::literal::parse_integer(text).and_then(|value| i128::try_from(value).ok())
        }
        ExprKind::Paren(inner) => integer_literal(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => integer_literal(operand).and_then(i128::checked_neg),
        _ => None,
    }
}

fn strip_parens(mut expr: &Expr) -> &Expr {
    while let ExprKind::Paren(inner) = &expr.kind {
        expr = inner;
    }
    expr
}

fn param_identifier(expr: &Expr, params: &BTreeSet<String>) -> bool {
    matches!(&strip_parens(expr).kind, ExprKind::Identifier(name) if params.contains(name))
}

fn neutral_binary(op: BinaryOp, left: &Expr, right: &Expr, params: &BTreeSet<String>) -> bool {
    let left_param = param_identifier(left, params);
    let right_param = param_identifier(right, params);
    let left_zero = integer_literal(left) == Some(0);
    let right_zero = integer_literal(right) == Some(0);
    let left_one = integer_literal(left) == Some(1);
    let right_one = integer_literal(right) == Some(1);
    match op {
        BinaryOp::Add | BinaryOp::BitOr | BinaryOp::BitXor => {
            (left_param && right_zero) || (right_param && left_zero)
        }
        BinaryOp::Subtract => left_param && right_zero,
        BinaryOp::Multiply => (left_param && right_one) || (right_param && left_one),
        _ => false,
    }
}

fn mentions_param(expr: &Expr, params: &BTreeSet<String>) -> bool {
    let mut found = false;
    super::super::extended::walk::visit_expr(expr, &mut |inner| {
        if let ExprKind::Identifier(name) = &inner.kind
            && params.contains(name)
        {
            found = true;
        }
    });
    found
}

fn check_neutral(
    ctx: &Context<'_>,
    expr: &Expr,
    params: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    let ExprKind::Binary { op, left, right } = &expr.kind else {
        return;
    };
    if !neutral_binary(*op, left, right, params) {
        return;
    }
    push(
        ctx,
        out,
        "E0543",
        "neutral operation on a parameter is a fake use; remove the parameter or use it for real dataflow"
            .to_owned(),
        expr.span,
        "delete the idle expression and drop parameters that are not needed by the function",
    );
}

fn scan_expr(ctx: &Context<'_>, expr: &Expr, params: &BTreeSet<String>, out: &mut Vec<Diagnostic>) {
    check_neutral(ctx, expr, params, out);
    match &expr.kind {
        ExprKind::Binary { left, right, .. } => {
            scan_expr(ctx, left, params, out);
            scan_expr(ctx, right, params, out);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => scan_expr(ctx, operand, params, out),
        ExprKind::Call { callee, args } => {
            scan_expr(ctx, callee, params, out);
            for argument in args {
                scan_expr(ctx, argument, params, out);
            }
        }
        ExprKind::Index { object, index } => {
            scan_expr(ctx, object, params, out);
            scan_expr(ctx, index, params, out);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                scan_expr(ctx, element, params, out);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => scan_expr(ctx, element, params, out),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_expr(ctx, &field.value, params, out);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr(ctx, condition, params, out);
            scan_block(ctx, then_branch, params, out);
            if let Some(branch) = else_branch {
                scan_expr(ctx, branch, params, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_expr(ctx, scrutinee, params, out);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    scan_expr(ctx, guard, params, out);
                }
                scan_expr(ctx, &arm.body, params, out);
            }
        }
        ExprKind::Block(block) => scan_block(ctx, block, params, out),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_expr(ctx, start, params, out);
            }
            if let Some(end) = end {
                scan_expr(ctx, end, params, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            scan_expr(ctx, target, params, out);
            scan_expr(ctx, value, params, out);
        }
        ExprKind::Return(Some(value)) => scan_expr(ctx, value, params, out),
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            scan_expr(ctx, inner, params, out);
        }
        ExprKind::Literal(_)
        | ExprKind::Identifier(_)
        | ExprKind::Return(None)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Sizeof(_)
        | ExprKind::Alignof(_) => {}
    }
}

fn scan_stmt(
    ctx: &Context<'_>,
    statement: &Stmt,
    params: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            if binding.name == "_"
                && let Some(init) = &binding.init
                && mentions_param(init, params)
            {
                push(
                    ctx,
                    out,
                    "E0543",
                    "binding a parameter to `_` is a fake use; remove the unused parameter"
                        .to_owned(),
                    statement.span,
                    "delete the `let _ = param` statement and remove the parameter from the signature",
                );
            }
            if let Some(init) = &binding.init {
                scan_expr(ctx, init, params, out);
            }
        }
        StmtKind::Expr(expr) => scan_expr(ctx, expr, params, out),
        StmtKind::ForRange(range) => {
            scan_expr(ctx, &range.start, params, out);
            scan_expr(ctx, &range.end, params, out);
            scan_block(ctx, &range.body, params, out);
        }
        StmtKind::ForC(loop_stmt) => {
            scan_stmt(ctx, &loop_stmt.init, params, out);
            scan_expr(ctx, &loop_stmt.condition, params, out);
            scan_stmt(ctx, &loop_stmt.step, params, out);
            scan_block(ctx, &loop_stmt.body, params, out);
        }
        StmtKind::While { condition, body } => {
            scan_expr(ctx, condition, params, out);
            scan_block(ctx, body, params, out);
        }
        StmtKind::Loop(body) => scan_block(ctx, body, params, out),
    }
}

fn scan_block(
    ctx: &Context<'_>,
    block: &Block,
    params: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    for statement in &block.statements {
        scan_stmt(ctx, statement, params, out);
    }
}

fn check_function(
    ctx: &Context<'_>,
    function: &bpc_parser::ast::FunctionItem,
    out: &mut Vec<Diagnostic>,
) {
    let params: BTreeSet<String> = function
        .params
        .iter()
        .map(|param| param.name.clone())
        .collect();
    if params.is_empty() {
        return;
    }
    scan_block(ctx, &function.body, &params, out);
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _span| {
        check_function(ctx, function, out);
    });
    for test in ctx.program.tests() {
        let params: BTreeSet<String> = test
            .properties
            .iter()
            .map(|param| param.name.clone())
            .collect();
        if !params.is_empty() {
            scan_block(ctx, &test.body, &params, out);
        }
    }
}
