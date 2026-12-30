use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, LetKeyword, Literal, Pattern, Stmt, StmtKind};

fn is_print_call(name: &str) -> bool {
    name.starts_with("print") || name.starts_with("log") || name == "assert" || name == "panic"
}

fn check_literal(ctx: &Context<'_>, expr: &Expr, allowed: bool, out: &mut Vec<Diagnostic>) {
    let ExprKind::Literal(Literal::String(text)) = &expr.kind else {
        return;
    };
    if allowed {
        return;
    }
    push(
        ctx,
        out,
        "E0546",
        format!("magic string literal \"{text}\" in logic must be a named constant"),
        expr.span,
        "declare a module-level or local const with a domain name and reference the constant instead",
    );
}

fn scan_expr(ctx: &Context<'_>, expr: &Expr, allowed: bool, out: &mut Vec<Diagnostic>) {
    check_literal(ctx, expr, allowed, out);
    match &expr.kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr(ctx, condition, allowed, out);
            scan_block(ctx, then_branch, allowed, out);
            if let Some(branch) = else_branch {
                scan_expr(ctx, branch, allowed, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_expr(ctx, scrutinee, allowed, out);
            for arm in arms {
                if !allowed && let Pattern::Literal(Literal::String(text)) = &arm.pattern {
                    push(
                        ctx,
                        out,
                        "E0546",
                        format!(
                            "magic string literal \"{text}\" in match pattern must be a named constant"
                        ),
                        arm.span,
                        "declare a const for the matched text and bind the pattern through that constant",
                    );
                }
                if let Some(guard) = &arm.guard {
                    scan_expr(ctx, guard, allowed, out);
                }
                scan_expr(ctx, &arm.body, allowed, out);
            }
        }
        ExprKind::Block(block) => scan_block(ctx, block, allowed, out),
        ExprKind::Binary { left, right, .. } => {
            scan_expr(ctx, left, allowed, out);
            scan_expr(ctx, right, allowed, out);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => scan_expr(ctx, operand, allowed, out),
        ExprKind::Call { callee, args } => {
            scan_expr(ctx, callee, allowed, out);
            let name = match &callee.kind {
                ExprKind::Identifier(name) => name.as_str(),
                _ => "",
            };
            let call_allowed = allowed || is_print_call(name);
            for argument in args {
                scan_expr(ctx, argument, call_allowed, out);
            }
        }
        ExprKind::Index { object, index } => {
            scan_expr(ctx, object, allowed, out);
            scan_expr(ctx, index, allowed, out);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                scan_expr(ctx, element, allowed, out);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => scan_expr(ctx, element, allowed, out),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_expr(ctx, &field.value, allowed, out);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_expr(ctx, start, allowed, out);
            }
            if let Some(end) = end {
                scan_expr(ctx, end, allowed, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            scan_expr(ctx, target, allowed, out);
            scan_expr(ctx, value, allowed, out);
        }
        ExprKind::Return(Some(value)) => scan_expr(ctx, value, allowed, out),
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            scan_expr(ctx, inner, allowed, out);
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

fn scan_stmt(ctx: &Context<'_>, statement: &Stmt, allowed: bool, out: &mut Vec<Diagnostic>) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            let init_allowed = allowed || binding.keyword == LetKeyword::Const;
            if let Some(init) = &binding.init {
                scan_expr(ctx, init, init_allowed, out);
            }
        }
        StmtKind::Expr(expr) => scan_expr(ctx, expr, allowed, out),
        StmtKind::ForRange(range) => {
            scan_expr(ctx, &range.start, allowed, out);
            scan_expr(ctx, &range.end, allowed, out);
            scan_block(ctx, &range.body, allowed, out);
        }
        StmtKind::ForC(loop_stmt) => {
            scan_stmt(ctx, &loop_stmt.init, allowed, out);
            scan_expr(ctx, &loop_stmt.condition, allowed, out);
            scan_stmt(ctx, &loop_stmt.step, allowed, out);
            scan_block(ctx, &loop_stmt.body, allowed, out);
        }
        StmtKind::While { condition, body } => {
            scan_expr(ctx, condition, allowed, out);
            scan_block(ctx, body, allowed, out);
        }
        StmtKind::Loop(body) => scan_block(ctx, body, allowed, out),
    }
}

fn scan_block(ctx: &Context<'_>, block: &Block, allowed: bool, out: &mut Vec<Diagnostic>) {
    for statement in &block.statements {
        scan_stmt(ctx, statement, allowed, out);
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _span| {
        scan_block(ctx, &function.body, false, out);
        for clause in &function.clauses {
            scan_expr(ctx, &clause.expr, false, out);
        }
    });
    for test in ctx.program.tests() {
        scan_block(ctx, &test.body, true, out);
    }
}
