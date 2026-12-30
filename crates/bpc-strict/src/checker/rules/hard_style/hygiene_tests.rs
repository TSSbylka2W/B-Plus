use super::{Context, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, Literal, Stmt, StmtKind};

const MIN_TEST_ARRAY: usize = 4;

fn literal_key(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text) | Literal::String(text) | Literal::Char(text)) => {
            Some(text.clone())
        }
        ExprKind::Literal(Literal::Bool(value)) => Some(value.to_string()),
        ExprKind::Paren(inner) => literal_key(inner),
        ExprKind::Unary {
            op: bpc_parser::ast::UnaryOp::Negate,
            operand,
        } => literal_key(operand).map(|key| format!("-{key}")),
        _ => None,
    }
}

fn numeric_value(expr: &Expr) -> Option<i128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => {
            crate::literal::parse_integer(text).and_then(|value| i128::try_from(value).ok())
        }
        ExprKind::Paren(inner) => numeric_value(inner),
        ExprKind::Unary {
            op: bpc_parser::ast::UnaryOp::Negate,
            operand,
        } => numeric_value(operand).and_then(i128::checked_neg),
        _ => None,
    }
}

fn check_array(ctx: &Context<'_>, expr: &Expr, elements: &[Expr], out: &mut Vec<Diagnostic>) {
    if elements.len() < MIN_TEST_ARRAY {
        push(
            ctx,
            out,
            "E0554",
            format!(
                "test array input has {} elements; use at least {MIN_TEST_ARRAY} varied values",
                elements.len()
            ),
            expr.span,
            "replace the trivial test vector with at least four nontrivial varied values",
        );
        return;
    }
    let keys: Option<Vec<String>> = elements.iter().map(literal_key).collect();
    if let Some(keys) = keys {
        if keys.windows(2).all(|pair| pair[0] == pair[1]) {
            push(
                ctx,
                out,
                "E0554",
                "test array input is constant; use varied data".to_owned(),
                expr.span,
                "populate the test array with distinct nontrivial values that exercise boundaries",
            );
            return;
        }
        if keys.windows(2).all(|pair| pair[0] <= pair[1]) {
            push(
                ctx,
                out,
                "E0554",
                "test array input is already sorted; use unsorted data".to_owned(),
                expr.span,
                "shuffle the test input so sorting or searching must do real work",
            );
            return;
        }
    }
    let numbers: Option<Vec<i128>> = elements.iter().map(numeric_value).collect();
    if let Some(numbers) = numbers {
        if numbers.windows(2).all(|pair| pair[0] == pair[1]) {
            push(
                ctx,
                out,
                "E0554",
                "test array input is constant; use varied data".to_owned(),
                expr.span,
                "populate the test array with distinct nontrivial values that exercise boundaries",
            );
        } else if numbers.windows(2).all(|pair| pair[0] <= pair[1]) {
            push(
                ctx,
                out,
                "E0554",
                "test array input is already sorted; use unsorted data".to_owned(),
                expr.span,
                "shuffle the test input so sorting or searching must do real work",
            );
        }
    }
}

fn check_call_strings(ctx: &Context<'_>, name: &str, args: &[Expr], out: &mut Vec<Diagnostic>) {
    if name == "assert" || name.starts_with("print") || name.starts_with("log") {
        return;
    }
    for argument in args {
        let text = match &argument.kind {
            ExprKind::Literal(Literal::String(text)) => text,
            ExprKind::Paren(inner) => match &inner.kind {
                ExprKind::Literal(Literal::String(text)) => text,
                _ => continue,
            },
            _ => continue,
        };
        if text.chars().count() > 1 {
            continue;
        }
        push(
            ctx,
            out,
            "E0554",
            format!(
                "test passes trivial string input \"{text}\"; use a nontrivial multi-character payload"
            ),
            argument.span,
            "replace empty or single-character parser input with a realistic multi-character value",
        );
    }
}

fn scan_call(
    ctx: &Context<'_>,
    callee: &Expr,
    args: &[Expr],
    inside_assert: bool,
    out: &mut Vec<Diagnostic>,
) {
    let name = match &callee.kind {
        ExprKind::Identifier(name) => Some(name.as_str()),
        _ => None,
    };
    if !inside_assert && let Some(name) = name {
        check_call_strings(ctx, name, args, out);
    }
    let next_assert = inside_assert || name == Some("assert");
    for argument in args {
        scan_expr(ctx, argument, next_assert, out);
    }
    scan_expr(ctx, callee, inside_assert, out);
}

fn scan_expr(ctx: &Context<'_>, expr: &Expr, inside_assert: bool, out: &mut Vec<Diagnostic>) {
    if let ExprKind::Call { callee, args } = &expr.kind {
        scan_call(ctx, callee, args, inside_assert, out);
        return;
    }
    match &expr.kind {
        ExprKind::Array(elements) => {
            check_array(ctx, expr, elements, out);
            for element in elements {
                scan_expr(ctx, element, inside_assert, out);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            scan_expr(ctx, left, inside_assert, out);
            scan_expr(ctx, right, inside_assert, out);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        }
        | ExprKind::ArrayRepeat {
            element: operand, ..
        }
        | ExprKind::Return(Some(operand)) => scan_expr(ctx, operand, inside_assert, out),
        ExprKind::Index { object, index } => {
            scan_expr(ctx, object, inside_assert, out);
            scan_expr(ctx, index, inside_assert, out);
        }
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_expr(ctx, &field.value, inside_assert, out);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr(ctx, condition, inside_assert, out);
            scan_block(ctx, then_branch, inside_assert, out);
            if let Some(branch) = else_branch {
                scan_expr(ctx, branch, inside_assert, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_expr(ctx, scrutinee, inside_assert, out);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    scan_expr(ctx, guard, inside_assert, out);
                }
                scan_expr(ctx, &arm.body, inside_assert, out);
            }
        }
        ExprKind::Block(block) => scan_block(ctx, block, inside_assert, out),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_expr(ctx, start, inside_assert, out);
            }
            if let Some(end) = end {
                scan_expr(ctx, end, inside_assert, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            scan_expr(ctx, target, inside_assert, out);
            scan_expr(ctx, value, inside_assert, out);
        }
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            scan_expr(ctx, inner, inside_assert, out);
        }
        ExprKind::Call { .. }
        | ExprKind::Literal(_)
        | ExprKind::Identifier(_)
        | ExprKind::Return(None)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Sizeof(_)
        | ExprKind::Alignof(_) => {}
    }
}

fn scan_stmt(ctx: &Context<'_>, statement: &Stmt, inside_assert: bool, out: &mut Vec<Diagnostic>) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            if let Some(init) = &binding.init {
                scan_expr(ctx, init, inside_assert, out);
            }
        }
        StmtKind::Expr(expr) => scan_expr(ctx, expr, inside_assert, out),
        StmtKind::ForRange(range) => {
            scan_expr(ctx, &range.start, inside_assert, out);
            scan_expr(ctx, &range.end, inside_assert, out);
            scan_block(ctx, &range.body, inside_assert, out);
        }
        StmtKind::ForC(loop_stmt) => {
            scan_stmt(ctx, &loop_stmt.init, inside_assert, out);
            scan_expr(ctx, &loop_stmt.condition, inside_assert, out);
            scan_stmt(ctx, &loop_stmt.step, inside_assert, out);
            scan_block(ctx, &loop_stmt.body, inside_assert, out);
        }
        StmtKind::While { condition, body } => {
            scan_expr(ctx, condition, inside_assert, out);
            scan_block(ctx, body, inside_assert, out);
        }
        StmtKind::Loop(body) => scan_block(ctx, body, inside_assert, out),
    }
}

fn scan_block(ctx: &Context<'_>, block: &Block, inside_assert: bool, out: &mut Vec<Diagnostic>) {
    for statement in &block.statements {
        scan_stmt(ctx, statement, inside_assert, out);
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for test in ctx.program.tests() {
        scan_block(ctx, &test.body, false, out);
    }
}
