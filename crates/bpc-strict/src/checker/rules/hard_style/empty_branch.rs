use super::super::extended::walk;
use super::{Context, push};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{Block, Expr, ExprKind, ItemKind, Program, Stmt, StmtKind};

fn report_span(out: &mut Vec<Diagnostic>, file: &str, span: ByteSpan, place: &str) {
    if span.start() >= 0x8000_0000 {
        return;
    }
    if let Ok(diagnostic) = Diagnostic::try_new(
        "E0536",
        bpc_diagnostics::Severity::Error,
        bpc_diagnostics::Stage::Frontend,
        format!("empty branch body in {place} is forbidden"),
    ) {
        out.push(
            diagnostic
                .with_file(file.to_owned())
                .with_span(span)
                .with_help(
                    "handle the case explicitly, return an error/status value, or remove the dead branch instead of silencing it with `{ }`",
                ),
        );
    }
}

fn check_expr(expr: &Expr, file: &str, out: &mut Vec<Diagnostic>) {
    match &expr.kind {
        ExprKind::If {
            then_branch,
            else_branch,
            ..
        } => {
            if then_branch.statements.is_empty() {
                report_span(out, file, then_branch.span, "`when`/`if` then-branch");
            }
            if let Some(branch) = else_branch
                && let ExprKind::Block(block) = &branch.kind
                && block.statements.is_empty()
            {
                report_span(out, file, block.span, "`otherwise`/`else` branch");
            }
        }
        ExprKind::Match { arms, .. } => {
            for arm in arms {
                if let ExprKind::Block(block) = &arm.body.kind
                    && block.statements.is_empty()
                {
                    report_span(out, file, block.span, "`match` arm");
                }
            }
        }
        _ => {}
    }
}

fn check_block_empty(file: &str, block: &Block, place: &str, out: &mut Vec<Diagnostic>) {
    if block.statements.is_empty() {
        report_span(out, file, block.span, place);
    }
}

fn check_stmt(statement: &Stmt, file: &str, out: &mut Vec<Diagnostic>) {
    match &statement.kind {
        StmtKind::ForRange(for_range) => {
            check_block_empty(file, &for_range.body, "`for` loop", out);
        }
        StmtKind::ForC(for_c) => check_block_empty(file, &for_c.body, "`for` loop", out),
        StmtKind::While { body, .. } => check_block_empty(file, body, "`while` loop", out),
        StmtKind::Loop(body) => check_block_empty(file, body, "`loop`", out),
        StmtKind::Let(_) | StmtKind::Expr(_) => {}
    }
}

fn scan_block(block: &Block, file: &str, out: &mut Vec<Diagnostic>) {
    for statement in &block.statements {
        check_stmt(statement, file, out);
    }
    walk::visit_block(block, &mut |expr| check_expr(expr, file, out));
}

pub fn check_program(program: &Program, file: &str) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for item in program.items() {
        if let ItemKind::Function(function) = &item.kind {
            scan_block(&function.body, file, &mut out);
        }
    }
    for test in program.tests() {
        scan_block(&test.body, file, &mut out);
    }
    out
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let _ = push;
    out.extend(check_program(ctx.program, ctx.file));
}
