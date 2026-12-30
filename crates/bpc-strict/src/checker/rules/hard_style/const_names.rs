use super::{Context, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{
    Block, Expr, ExprKind, ItemKind, LetKeyword, LetStmt, Literal, SizeofOperand, StateMember,
    Stmt, StmtKind,
};

const PREFIXES: [&str; 8] = [
    "CONST_", "NUM_", "VAL_", "MAGIC_", "SLOT_", "IDX_", "K_", "N_",
];

fn is_meaningless_name(name: &str, value: u128) -> bool {
    let uppercase = name.to_ascii_uppercase();
    let mut rest = uppercase.as_str();
    while let Some(stripped) = PREFIXES.iter().find_map(|prefix| rest.strip_prefix(prefix)) {
        rest = stripped;
    }
    if rest.is_empty() || !rest.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    rest.parse::<u128>().is_ok_and(|parsed| parsed == value)
}

fn integer_literal(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => Some(text.as_str()),
        ExprKind::Paren(inner) => integer_literal(inner),
        _ => None,
    }
}

fn check_const(
    ctx: &Context<'_>,
    binding: &LetStmt,
    span: bpc_diagnostics::ByteSpan,
    out: &mut Vec<Diagnostic>,
) {
    if binding.keyword != LetKeyword::Const {
        return;
    }
    let Some(init) = &binding.init else {
        return;
    };
    let Some(text) = integer_literal(init) else {
        return;
    };
    let Some(value) = crate::literal::parse_integer(text) else {
        return;
    };
    if !is_meaningless_name(&binding.name, value) {
        return;
    }
    push(
        ctx,
        out,
        "E0540",
        format!(
            "constant `{}` only repeats its numeric value `{text}`",
            binding.name
        ),
        span,
        "rename the constant by its domain role, for example MAX_RETRIES or HEADER_BYTES",
    );
}

fn scan_expr(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    match &expr.kind {
        ExprKind::Binary { left, right, .. } => {
            scan_expr(ctx, left, out);
            scan_expr(ctx, right, out);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        }
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Paren(operand) => scan_expr(ctx, operand, out),
        ExprKind::Call { callee, args } => {
            scan_expr(ctx, callee, out);
            for arg in args {
                scan_expr(ctx, arg, out);
            }
        }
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
        ExprKind::Sizeof(SizeofOperand::Expr(inner))
        | ExprKind::Alignof(SizeofOperand::Expr(inner)) => scan_expr(ctx, inner, out),
        ExprKind::Literal(_)
        | ExprKind::Identifier(_)
        | ExprKind::Return(None)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Sizeof(SizeofOperand::Type(_))
        | ExprKind::Alignof(SizeofOperand::Type(_)) => {}
    }
}

fn scan_stmt(ctx: &Context<'_>, statement: &Stmt, out: &mut Vec<Diagnostic>) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            check_const(ctx, binding, statement.span, out);
            if let Some(init) = &binding.init {
                scan_expr(ctx, init, out);
            }
        }
        StmtKind::Expr(expr) => scan_expr(ctx, expr, out),
        StmtKind::ForRange(for_range) => {
            scan_expr(ctx, &for_range.start, out);
            scan_expr(ctx, &for_range.end, out);
            scan_block(ctx, &for_range.body, out);
        }
        StmtKind::ForC(for_c) => {
            scan_stmt(ctx, &for_c.init, out);
            scan_expr(ctx, &for_c.condition, out);
            scan_stmt(ctx, &for_c.step, out);
            scan_block(ctx, &for_c.body, out);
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

fn scan_item(ctx: &Context<'_>, item: &bpc_parser::ast::Item, out: &mut Vec<Diagnostic>) {
    match &item.kind {
        ItemKind::Function(function) => scan_block(ctx, &function.body, out),
        ItemKind::Entry(entry) => scan_block(ctx, &entry.body, out),
        ItemKind::Global(statement) => scan_stmt(ctx, statement, out),
        ItemKind::State(state) => {
            for member in &state.members {
                match member {
                    StateMember::Var(statement) => scan_stmt(ctx, statement, out),
                    StateMember::Entry(block) | StateMember::Exit(block) => {
                        scan_block(ctx, block, out);
                    }
                    StateMember::Transition(transition) => {
                        if let Some(body) = &transition.body {
                            scan_block(ctx, body, out);
                        }
                    }
                }
            }
        }
        ItemKind::Pipeline(pipeline) => {
            for resource in &pipeline.resources {
                for statement in &resource.statements {
                    scan_stmt(ctx, statement, out);
                }
            }
            for pass in &pipeline.passes {
                for statement in &pass.statements {
                    scan_stmt(ctx, statement, out);
                }
            }
        }
        ItemKind::Impl(implementation) => {
            for method in &implementation.methods {
                scan_block(ctx, &method.body, out);
            }
        }
        ItemKind::Struct(_)
        | ItemKind::Enum(_)
        | ItemKind::Import(_)
        | ItemKind::Trait(_)
        | ItemKind::Fire(_) => {}
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        scan_item(ctx, item, out);
    }
    for test in ctx.program.tests() {
        scan_block(ctx, &test.body, out);
    }
}
