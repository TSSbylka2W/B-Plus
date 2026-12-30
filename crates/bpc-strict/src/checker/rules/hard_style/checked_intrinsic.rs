use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{AssignOp, BinaryOp, Block, Expr, ExprKind, Stmt, StmtKind};

fn checked_name(name: &str) -> bool {
    name.starts_with("checked_") || name.starts_with("saturating_")
}

fn forbidden_expr(expr: &Expr) -> Option<&'static str> {
    match &expr.kind {
        ExprKind::If { .. } => Some("a conditional `if`"),
        ExprKind::Binary {
            op: BinaryOp::Divide,
            ..
        }
        | ExprKind::Assign {
            op: AssignOp::DivideAssign,
            ..
        } => Some("division `/`"),
        ExprKind::Binary {
            op: BinaryOp::Remainder,
            ..
        }
        | ExprKind::Assign {
            op: AssignOp::RemainderAssign,
            ..
        } => Some("remainder `%`"),
        _ => None,
    }
}

fn scan_while_expr(expr: &Expr, found: &mut Option<(ByteSpan, &'static str)>) {
    if found.is_some() {
        return;
    }
    match &expr.kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_while_expr(condition, found);
            scan_while_block(then_branch, found);
            if let Some(branch) = else_branch {
                scan_while_expr(branch, found);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_while_expr(scrutinee, found);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    scan_while_expr(guard, found);
                }
                scan_while_expr(&arm.body, found);
            }
        }
        ExprKind::Block(block) => scan_while_block(block, found),
        ExprKind::Binary { left, right, .. } => {
            scan_while_expr(left, found);
            scan_while_expr(right, found);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => scan_while_expr(operand, found),
        ExprKind::Call { callee, args } => {
            scan_while_expr(callee, found);
            for arg in args {
                scan_while_expr(arg, found);
            }
        }
        ExprKind::Index { object, index } => {
            scan_while_expr(object, found);
            scan_while_expr(index, found);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                scan_while_expr(element, found);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => scan_while_expr(element, found),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_while_expr(&field.value, found);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_while_expr(start, found);
            }
            if let Some(end) = end {
                scan_while_expr(end, found);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            scan_while_expr(target, found);
            scan_while_expr(value, found);
        }
        ExprKind::Return(Some(value)) => scan_while_expr(value, found),
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            scan_while_expr(inner, found);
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

fn scan_while_stmt(statement: &Stmt, found: &mut Option<(ByteSpan, &'static str)>) {
    if found.is_some() {
        return;
    }
    match &statement.kind {
        StmtKind::While { condition, body } => {
            *found = Some((statement.span, "a conditional `while`"));
            scan_while_expr(condition, found);
            scan_while_block(body, found);
        }
        StmtKind::ForRange(range) => {
            scan_while_expr(&range.start, found);
            scan_while_expr(&range.end, found);
            scan_while_block(&range.body, found);
        }
        StmtKind::ForC(loop_stmt) => {
            scan_while_stmt(&loop_stmt.init, found);
            scan_while_expr(&loop_stmt.condition, found);
            scan_while_stmt(&loop_stmt.step, found);
            scan_while_block(&loop_stmt.body, found);
        }
        StmtKind::Loop(body) => scan_while_block(body, found),
        StmtKind::Let(binding) => {
            if let Some(init) = &binding.init {
                scan_while_expr(init, found);
            }
        }
        StmtKind::Expr(expr) => scan_while_expr(expr, found),
    }
}

fn scan_while_block(block: &Block, found: &mut Option<(ByteSpan, &'static str)>) {
    for statement in &block.statements {
        if found.is_some() {
            break;
        }
        scan_while_stmt(statement, found);
    }
}

fn recursive_call(expr: &Expr, name: &str) -> bool {
    let ExprKind::Call { callee, .. } = &expr.kind else {
        return false;
    };
    match &callee.kind {
        ExprKind::Identifier(callee_name) => callee_name == name,
        ExprKind::Member {
            name: method_name, ..
        } => method_name == name,
        _ => false,
    }
}

fn first_violation(block: &Block, name: &str) -> Option<(ByteSpan, &'static str)> {
    let mut found = None;
    walk::visit_block(block, &mut |expr| {
        if found.is_some() {
            return;
        }
        if recursive_call(expr, name) {
            found = Some((expr.span, "a recursive call"));
        } else if let Some(kind) = forbidden_expr(expr) {
            found = Some((expr.span, kind));
        }
    });
    if found.is_none() {
        scan_while_block(block, &mut found);
    }
    found
}

fn report(ctx: &Context<'_>, out: &mut Vec<Diagnostic>, name: &str, span: ByteSpan, kind: &str) {
    push(
        ctx,
        out,
        "E0559",
        format!(
            "`{name}` uses {kind} instead of a direct native checked or saturating intrinsic call"
        ),
        span,
        "replace the body with a direct call to the native intrinsic (`__builtin_checked_*`, `checked_add_i64`, `checked_mul_i64`, or `saturating_*`) backed by `add`/`imul` and the CPU `OF` flag",
    );
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _span| {
        if !checked_name(&function.name) {
            return;
        }
        if let Some((span, kind)) = first_violation(&function.body, &function.name) {
            report(ctx, out, &function.name, span, kind);
        }
    });
}
