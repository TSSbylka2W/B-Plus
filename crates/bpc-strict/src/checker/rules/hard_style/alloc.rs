use super::{Context, push_with_fix};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, FunctionItem, ItemKind, Stmt, StmtKind};

const ALLOC_CALLS: [&str; 3] = ["mem_alloc", "mem_alloc_zeroed", "__bpc_arena_alloc"];

struct AllocSite {
    span: bpc_diagnostics::ByteSpan,
    in_loop: bool,
}

fn callee_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name.as_str()),
        _ => None,
    }
}

fn is_alloc_call(expr: &Expr) -> bool {
    let ExprKind::Call { callee, .. } = &expr.kind else {
        return false;
    };
    callee_name(callee).is_some_and(|name| ALLOC_CALLS.contains(&name))
}

fn scan_block(block: &Block, in_loop: bool, out: &mut Vec<AllocSite>) {
    for statement in &block.statements {
        scan_stmt(statement, in_loop, out);
    }
}

fn scan_stmt(statement: &Stmt, in_loop: bool, out: &mut Vec<AllocSite>) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &let_stmt.init {
                scan_expr(init, in_loop, out);
            }
        }
        StmtKind::Expr(expr) => scan_expr(expr, in_loop, out),
        StmtKind::ForRange(for_range) => {
            scan_expr(&for_range.start, in_loop, out);
            scan_expr(&for_range.end, in_loop, out);
            scan_block(&for_range.body, true, out);
        }
        StmtKind::ForC(for_c) => {
            scan_stmt(&for_c.init, in_loop, out);
            scan_expr(&for_c.condition, in_loop, out);
            scan_stmt(&for_c.step, in_loop, out);
            scan_block(&for_c.body, true, out);
        }
        StmtKind::While { condition, body } => {
            scan_expr(condition, in_loop, out);
            scan_block(body, true, out);
        }
        StmtKind::Loop(body) => scan_block(body, true, out),
    }
}

fn scan_expr(expr: &Expr, in_loop: bool, out: &mut Vec<AllocSite>) {
    if is_alloc_call(expr) {
        out.push(AllocSite {
            span: expr.span,
            in_loop,
        });
    }
    match &expr.kind {
        ExprKind::Binary { left, right, .. } => {
            scan_expr(left, in_loop, out);
            scan_expr(right, in_loop, out);
        }
        ExprKind::Unary { operand, .. } => scan_expr(operand, in_loop, out),
        ExprKind::Call { callee, args } => {
            scan_expr(callee, in_loop, out);
            for arg in args {
                scan_expr(arg, in_loop, out);
            }
        }
        ExprKind::Member { object, .. } => scan_expr(object, in_loop, out),
        ExprKind::Index { object, index } => {
            scan_expr(object, in_loop, out);
            scan_expr(index, in_loop, out);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                scan_expr(element, in_loop, out);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => scan_expr(element, in_loop, out),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_expr(&field.value, in_loop, out);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr(condition, in_loop, out);
            scan_block(then_branch, in_loop, out);
            if let Some(branch) = else_branch {
                scan_expr(branch, in_loop, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_expr(scrutinee, in_loop, out);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    scan_expr(guard, in_loop, out);
                }
                scan_expr(&arm.body, in_loop, out);
            }
        }
        ExprKind::Block(block) => scan_block(block, in_loop, out),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_expr(start, in_loop, out);
            }
            if let Some(end) = end {
                scan_expr(end, in_loop, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            scan_expr(target, in_loop, out);
            scan_expr(value, in_loop, out);
        }
        ExprKind::Return(Some(value)) => scan_expr(value, in_loop, out),
        ExprKind::Try(inner) | ExprKind::Paren(inner) => scan_expr(inner, in_loop, out),
        ExprKind::Cast { operand, .. } => scan_expr(operand, in_loop, out),
        _ => {}
    }
}

fn is_init_alloc(function: &FunctionItem) -> bool {
    function
        .attributes
        .iter()
        .any(|attribute| attribute.name == "init_alloc")
}

fn check_function(ctx: &Context<'_>, function: &FunctionItem, out: &mut Vec<Diagnostic>) {
    let mut sites = Vec::new();
    scan_block(&function.body, false, &mut sites);
    if sites.is_empty() {
        return;
    }
    let init = is_init_alloc(function);
    if !init {
        for site in &sites {
            push_with_fix(
                ctx,
                out,
                "E0520",
                format!(
                    "allocation inside `{}` is forbidden: mem_alloc is allowed only once in an #[init_alloc] function",
                    function.name
                ),
                site.span,
                "preallocate one aligned start arena in an #[init_alloc] function and pass a view or slice instead of calling mem_alloc",
                "replace mem_alloc with a preallocated view or slice from the start arena",
                "0",
            );
        }
        return;
    }
    for (index, site) in sites.iter().enumerate() {
        if index > 0 || site.in_loop {
            push_with_fix(
                ctx,
                out,
                "E0520",
                format!(
                    "init function `{}` must allocate at most once and never inside a loop",
                    function.name
                ),
                site.span,
                "allocate one aligned start arena once before any loop and slice it with views",
                "replace extra mem_alloc with a view or slice from the start arena",
                "0",
            );
        }
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        if let ItemKind::Function(function) = &item.kind {
            check_function(ctx, function, out);
        }
    }
}
