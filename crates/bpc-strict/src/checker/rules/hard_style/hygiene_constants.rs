use super::{Context, each_function, push};
use super::hygiene_constants_usage::count_block;
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{Block, Expr, ExprKind, ItemKind, LetKeyword, LetStmt, Stmt, StmtKind};

const UNIT_WORDS: [&str; 7] = [
    "TIMEOUT", "DELAY", "INTERVAL", "SIZE", "BUFFER", "LIMIT", "CAPACITY",
];
const UNIT_SUFFIXES: [&str; 7] = ["_MS", "_US", "_SEC", "_BYTES", "_KB", "_MB", "_ITEMS"];

fn check_unit_name(ctx: &Context<'_>, out: &mut Vec<Diagnostic>, name: &str, span: ByteSpan) {
    let upper = name.to_ascii_uppercase();
    let mut tokens = upper.split('_');
    let offending = tokens.find(|token| UNIT_WORDS.contains(token));
    let Some(word) = offending else {
        return;
    };
    if UNIT_SUFFIXES.iter().any(|suffix| upper.ends_with(suffix)) {
        return;
    }
    push(
        ctx,
        out,
        "E0552",
        format!("constant `{name}` carries `{word}` but has no measurement unit suffix"),
        span,
        "end the constant name with _MS, _US, _SEC, _BYTES, _KB, _MB, or _ITEMS so the unit is unambiguous",
    );
}


fn collect_local_consts(block: &Block, constants: &mut Vec<(String, ByteSpan)>) {
    for statement in &block.statements {
        match &statement.kind {
            StmtKind::Let(binding) if binding.keyword == LetKeyword::Const => {
                constants.push((binding.name.clone(), statement.span));
                if let Some(init) = &binding.init {
                    collect_expr_consts(init, constants);
                }
            }
            StmtKind::Let(binding) => {
                if let Some(init) = &binding.init {
                    collect_expr_consts(init, constants);
                }
            }
            StmtKind::Expr(expr) => collect_expr_consts(expr, constants),
            StmtKind::ForRange(range) => collect_local_consts(&range.body, constants),
            StmtKind::ForC(loop_stmt) => {
                let outer = Block {
                    statements: vec![(*loop_stmt.init).clone()],
                    span: loop_stmt.init.span,
                };
                collect_local_consts(&outer, constants);
                collect_local_consts(&loop_stmt.body, constants);
            }
            StmtKind::While { body, .. } | StmtKind::Loop(body) => {
                collect_local_consts(body, constants);
            }
        }
    }
}

fn collect_expr_consts(expr: &Expr, constants: &mut Vec<(String, ByteSpan)>) {
    match &expr.kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_expr_consts(condition, constants);
            collect_local_consts(then_branch, constants);
            if let Some(branch) = else_branch {
                collect_expr_consts(branch, constants);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_expr_consts(scrutinee, constants);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    collect_expr_consts(guard, constants);
                }
                collect_expr_consts(&arm.body, constants);
            }
        }
        ExprKind::Block(block) => collect_local_consts(block, constants),
        ExprKind::Binary { left, right, .. } => {
            collect_expr_consts(left, constants);
            collect_expr_consts(right, constants);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => collect_expr_consts(operand, constants),
        ExprKind::Index { object, index } => {
            collect_expr_consts(object, constants);
            collect_expr_consts(index, constants);
        }
        ExprKind::Call { callee, args } => {
            collect_expr_consts(callee, constants);
            for argument in args {
                collect_expr_consts(argument, constants);
            }
        }
        ExprKind::Array(elements) => {
            for element in elements {
                collect_expr_consts(element, constants);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => collect_expr_consts(element, constants),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                collect_expr_consts(&field.value, constants);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_expr_consts(start, constants);
            }
            if let Some(end) = end {
                collect_expr_consts(end, constants);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            collect_expr_consts(target, constants);
            collect_expr_consts(value, constants);
        }
        ExprKind::Return(Some(value)) => collect_expr_consts(value, constants),
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            collect_expr_consts(inner, constants);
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

fn check_binding(ctx: &Context<'_>, binding: &LetStmt, span: ByteSpan, out: &mut Vec<Diagnostic>) {
    check_unit_name(ctx, out, &binding.name, span);
}

fn check_body(ctx: &Context<'_>, block: &Block, out: &mut Vec<Diagnostic>) {
    let mut constants = Vec::new();
    collect_local_consts(block, &mut constants);
    for (name, span) in constants {
        check_unit_name(ctx, out, &name, span);
        if count_block(block, &name) < 2 {
            push(
                ctx,
                out,
                "E0542",
                format!("local constant `{name}` is used fewer than 2 times"),
                span,
                "move the constant to module level at the top of the file or use it in at least two places",
            );
        }
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        if let ItemKind::Global(Stmt {
            kind: StmtKind::Let(binding),
            span,
        }) = &item.kind
        {
            check_binding(ctx, binding, *span, out);
        }
    }
    each_function(ctx.program, &mut |function, _span| {
        check_body(ctx, &function.body, out);
    });
    for test in ctx.program.tests() {
        check_body(ctx, &test.body, out);
    }
}
