use super::{Context, each_function, push};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{Block, Expr, ExprKind, ItemKind, Stmt, StmtKind};

const TRASH_BASES: [&str; 17] = [
    "tmp", "temp", "val", "var", "data", "res", "ret", "item", "obj", "arg", "param", "foo", "bar",
    "baz", "helper", "util", "func",
];
const ALLOWED_SINGLE: [char; 11] = ['a', 'b', 'i', 'j', 'k', 'n', 'x', 'y', 'z', 'w', 'h'];

fn is_trash(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let trimmed = lower.trim_end_matches(|character: char| character.is_ascii_digit());
    let base = trimmed.strip_suffix('_').unwrap_or(trimmed);
    if TRASH_BASES.contains(&base) {
        return true;
    }
    let mut characters = lower.chars();
    if let (Some(character), None) = (characters.next(), characters.next()) {
        return character.is_ascii_alphabetic() && !ALLOWED_SINGLE.contains(&character);
    }
    false
}

fn check_name(
    ctx: &Context<'_>,
    out: &mut Vec<Diagnostic>,
    name: &str,
    span: ByteSpan,
    role: &str,
) {
    if name == "_" || !is_trash(name) {
        return;
    }
    push(
        ctx,
        out,
        "E0541",
        format!("garbage {role} name `{name}` is forbidden"),
        span,
        "rename the identifier after its domain role instead of placeholder abbreviations or single letters",
    );
}

fn scan_expr(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    match &expr.kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr(ctx, condition, out);
            scan_block(ctx, then_branch, out);
            if let Some(branch) = else_branch {
                scan_expr(ctx, branch, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_expr(ctx, scrutinee, out);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    scan_expr(ctx, guard, out);
                }
                scan_expr(ctx, &arm.body, out);
            }
        }
        ExprKind::Block(block) => scan_block(ctx, block, out),
        ExprKind::Binary { left, right, .. } => {
            scan_expr(ctx, left, out);
            scan_expr(ctx, right, out);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. } => scan_expr(ctx, operand, out),
        ExprKind::Call { callee, args } => {
            scan_expr(ctx, callee, out);
            for argument in args {
                scan_expr(ctx, argument, out);
            }
        }
        ExprKind::Member { object, .. } => scan_expr(ctx, object, out),
        ExprKind::Index { object, index } => {
            scan_expr(ctx, object, out);
            scan_expr(ctx, index, out);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                scan_expr(ctx, element, out);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => scan_expr(ctx, element, out),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_expr(ctx, &field.value, out);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_expr(ctx, start, out);
            }
            if let Some(end) = end {
                scan_expr(ctx, end, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            scan_expr(ctx, target, out);
            scan_expr(ctx, value, out);
        }
        ExprKind::Return(Some(value)) => scan_expr(ctx, value, out),
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            scan_expr(ctx, inner, out);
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
            check_name(ctx, out, &binding.name, statement.span, "variable");
            if let Some(init) = &binding.init {
                scan_expr(ctx, init, out);
            }
        }
        StmtKind::Expr(expr) => scan_expr(ctx, expr, out),
        StmtKind::ForRange(range) => {
            check_name(ctx, out, &range.name, statement.span, "loop variable");
            scan_expr(ctx, &range.start, out);
            scan_expr(ctx, &range.end, out);
            scan_block(ctx, &range.body, out);
        }
        StmtKind::ForC(loop_stmt) => {
            scan_stmt(ctx, &loop_stmt.init, out);
            scan_expr(ctx, &loop_stmt.condition, out);
            scan_stmt(ctx, &loop_stmt.step, out);
            scan_block(ctx, &loop_stmt.body, out);
        }
        StmtKind::While { condition, body } => {
            scan_expr(ctx, condition, out);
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
    for item in ctx.program.items() {
        match &item.kind {
            ItemKind::Struct(structure) => {
                check_name(ctx, out, &structure.name, item.span, "type");
                for field in &structure.fields {
                    check_name(ctx, out, &field.name, field.span, "field");
                }
            }
            ItemKind::Enum(enumeration) => {
                check_name(ctx, out, &enumeration.name, item.span, "type");
                for variant in &enumeration.variants {
                    check_name(ctx, out, &variant.name, item.span, "variant");
                }
            }
            _ => {}
        }
    }
    each_function(ctx.program, &mut |function, span| {
        check_name(ctx, out, &function.name, span, "function");
        for param in &function.params {
            check_name(ctx, out, &param.name, span, "parameter");
        }
        scan_block(ctx, &function.body, out);
    });
    for test in ctx.program.tests() {
        scan_block(ctx, &test.body, out);
    }
}
