use super::super::extended::walk;
pub(super) use super::duplicate_branch_same::{same_block, same_stmt};
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use bpc_parser::ast::{Block, ExprKind, ItemKind, Program, Stmt, StmtKind};


fn report(out: &mut Vec<Diagnostic>, file: &str, span: ByteSpan, message: &str) {
    if let Ok(diagnostic) = Diagnostic::try_new(
        "E0558",
        Severity::Error,
        Stage::Frontend,
        message.to_owned(),
    ) {
        out.push(
            diagnostic
                .with_file(file.to_owned())
                .with_span(span)
                .with_help("remove the redundant branch or make each branch perform distinct work"),
        );
    }
}

fn returns(statement: &Stmt) -> bool {
    matches!(
        &statement.kind,
        StmtKind::Expr(expr) if matches!(expr.kind, ExprKind::Return(_))
    )
}

fn scan_block(block: &Block, file: &str, out: &mut Vec<Diagnostic>) {
    for (index, statement) in block.statements.iter().enumerate() {
        if let StmtKind::Expr(expr) = &statement.kind
            && let ExprKind::If {
                then_branch,
                else_branch: None,
                ..
            } = &expr.kind
            && let [only] = then_branch.statements.as_slice()
            && returns(only)
            && let Some(next) = block.statements.get(index + 1)
            && returns(next)
            && same_stmt(only, next)
        {
            report(
                out,
                file,
                expr.span,
                "conditional return repeats the following return statement",
            );
        }
        let nested = match &statement.kind {
            StmtKind::ForRange(for_range) => Some(&for_range.body),
            StmtKind::ForC(for_c) => Some(&for_c.body),
            StmtKind::While { body, .. } | StmtKind::Loop(body) => Some(body),
            StmtKind::Let(_) | StmtKind::Expr(_) => None,
        };
        if let Some(body) = nested {
            scan_block(body, file, out);
        }
    }
}

fn scan_branches(block: &Block, file: &str, out: &mut Vec<Diagnostic>) {
    walk::visit_block(block, &mut |expr| {
        if let ExprKind::If {
            then_branch,
            else_branch: Some(branch),
            ..
        } = &expr.kind
            && let ExprKind::Block(else_block) = &branch.kind
            && same_block(then_branch, else_block)
        {
            report(
                out,
                file,
                expr.span,
                "identical `if` and `else` branches are forbidden",
            );
        }
    });
}

pub fn check_program(program: &Program, file: &str) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for item in program.items() {
        if let ItemKind::Function(function) = &item.kind {
            scan_block(&function.body, file, &mut out);
            scan_branches(&function.body, file, &mut out);
        }
    }
    for test in program.tests() {
        scan_block(&test.body, file, &mut out);
        scan_branches(&test.body, file, &mut out);
    }
    out
}

pub(super) fn check(ctx: &super::Context<'_>, out: &mut Vec<Diagnostic>) {
    out.extend(check_program(ctx.program, ctx.file));
}
