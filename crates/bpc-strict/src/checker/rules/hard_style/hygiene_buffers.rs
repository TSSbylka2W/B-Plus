use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Block, Expr, ExprKind, Literal, Stmt, StmtKind};

fn offset_like(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("offset")
        || lower.contains("cursor")
        || lower.contains("position")
        || matches!(
            lower.as_str(),
            "pos" | "at" | "start" | "index" | "idx" | "ptr"
        )
        || lower.ends_with("_at")
        || lower.ends_with("_off")
        || lower.ends_with("_pos")
}

fn strip(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Paren(inner) => strip(inner),
        _ => expr,
    }
}

fn offset_identifier(expr: &Expr) -> bool {
    matches!(&strip(expr).kind, ExprKind::Identifier(name) if offset_like(name))
}

fn is_int(expr: &Expr) -> bool {
    matches!(&strip(expr).kind, ExprKind::Literal(Literal::Int(_)))
}

fn manual_offset(expr: &Expr) -> bool {
    let ExprKind::Binary { op, left, right } = &strip(expr).kind else {
        return false;
    };
    if !matches!(op, BinaryOp::Add | BinaryOp::Subtract) {
        return false;
    }
    (offset_identifier(left)
        && (is_int(right) || matches!(strip(right).kind, ExprKind::Identifier(_))))
        || (offset_identifier(right)
            && (is_int(left) || matches!(strip(left).kind, ExprKind::Identifier(_))))
}

fn buffer_call(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("mem_")
        || lower.contains("read")
        || lower.contains("write")
        || lower.contains("append")
        || lower.contains("emit")
        || lower.contains("pack")
        || lower.contains("cursor")
        || lower.contains("buffer")
        || lower.contains("fill")
}

fn check_offset_expr(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    if !manual_offset(expr) {
        return;
    }
    push(
        ctx,
        out,
        "E0555",
        "manual buffer offset arithmetic is forbidden; use a cursor struct (PacketWriter/ByteReader)"
            .to_owned(),
        expr.span,
        "replace `offset + n` computations with a cursor field advanced by the reader/writer helper",
    );
}

fn comparison_has_addition(expr: &Expr) -> bool {
    fn side_adds(expr: &Expr) -> bool {
        let ExprKind::Binary { op, left, right } = &strip(expr).kind else {
            return false;
        };
        if *op != BinaryOp::Add {
            return false;
        }
        let left_literal = is_int(left);
        let right_literal = is_int(right);
        if left_literal && right_literal {
            return false;
        }
        let left_var = matches!(strip(left).kind, ExprKind::Identifier(_));
        let right_var = matches!(strip(right).kind, ExprKind::Identifier(_));
        left_var || right_var
    }
    let ExprKind::Binary { op, left, right } = &expr.kind else {
        return false;
    };
    if !matches!(
        op,
        BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
    ) {
        return false;
    }
    side_adds(left) || side_adds(right)
}

fn check_bounds_expr(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    if !comparison_has_addition(expr) {
        return;
    }
    push(
        ctx,
        out,
        "E0556",
        "overflow-prone bounds check adds offsets; use a subtraction guard (capacity - position >= length)"
            .to_owned(),
        expr.span,
        "rewrite `position + length > capacity` as `capacity - position >= length` so the check cannot overflow",
    );
}

fn scan_expr(ctx: &Context<'_>, expr: &Expr, buffer_arg: bool, out: &mut Vec<Diagnostic>) {
    if buffer_arg {
        check_offset_expr(ctx, expr, out);
    }
    check_bounds_expr(ctx, expr, out);
    match &expr.kind {
        ExprKind::Binary { left, right, .. } => {
            scan_expr(ctx, left, false, out);
            scan_expr(ctx, right, false, out);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. } => scan_expr(ctx, operand, false, out),
        ExprKind::Member { object, .. } => scan_expr(ctx, object, false, out),
        ExprKind::Call { callee, args } => {
            scan_expr(ctx, callee, false, out);
            let name = match &callee.kind {
                ExprKind::Identifier(name) => name.as_str(),
                _ => "",
            };
            let accepts_buffer = buffer_call(name);
            for argument in args {
                scan_expr(ctx, argument, accepts_buffer, out);
            }
        }
        ExprKind::Index { object, index } => {
            scan_expr(ctx, object, false, out);
            if manual_offset(index) {
                check_offset_expr(ctx, index, out);
            }
            scan_expr(ctx, index, false, out);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                scan_expr(ctx, element, false, out);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => scan_expr(ctx, element, false, out),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_expr(ctx, &field.value, false, out);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr(ctx, condition, false, out);
            scan_block(ctx, then_branch, out);
            if let Some(branch) = else_branch {
                scan_expr(ctx, branch, false, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_expr(ctx, scrutinee, false, out);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    scan_expr(ctx, guard, false, out);
                }
                scan_expr(ctx, &arm.body, false, out);
            }
        }
        ExprKind::Block(block) => scan_block(ctx, block, out),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_expr(ctx, start, false, out);
            }
            if let Some(end) = end {
                scan_expr(ctx, end, false, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            scan_expr(ctx, target, false, out);
            scan_expr(ctx, value, false, out);
        }
        ExprKind::Return(Some(value)) => scan_expr(ctx, value, false, out),
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            scan_expr(ctx, inner, false, out);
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

fn scan_stmt(ctx: &Context<'_>, statement: &Stmt, out: &mut Vec<Diagnostic>) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            if let Some(init) = &binding.init {
                scan_expr(ctx, init, false, out);
            }
        }
        StmtKind::Expr(expr) => scan_expr(ctx, expr, false, out),
        StmtKind::ForRange(range) => {
            scan_expr(ctx, &range.start, false, out);
            scan_expr(ctx, &range.end, false, out);
            scan_block(ctx, &range.body, out);
        }
        StmtKind::ForC(loop_stmt) => {
            scan_stmt(ctx, &loop_stmt.init, out);
            scan_expr(ctx, &loop_stmt.condition, false, out);
            scan_stmt(ctx, &loop_stmt.step, out);
            scan_block(ctx, &loop_stmt.body, out);
        }
        StmtKind::While { condition, body } => {
            scan_expr(ctx, condition, false, out);
            scan_block(ctx, body, out);
        }
        StmtKind::Loop(body) => scan_block(ctx, body, out),
    }
}

fn scan_block(ctx: &Context<'_>, block: &Block, out: &mut Vec<Diagnostic>) {
    for statement in &block.statements {
        scan_stmt(ctx, statement, out);
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _span| {
        scan_block(ctx, &function.body, out);
    });
    for test in ctx.program.tests() {
        scan_block(ctx, &test.body, out);
    }
}
