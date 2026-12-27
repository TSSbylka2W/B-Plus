use super::super::extended::walk;
use super::copy_paste_hash::{block_hash, stmt_hash};
use super::{Context, push_with_fix};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, ExprKind, ItemKind, Stmt, StmtKind};
use std::collections::{BTreeMap, BTreeSet};

const MIN_RUN: usize = 3;
const MIN_DUPLICATE_NODES: usize = 6;

fn report_run(ctx: &Context<'_>, statement: &Stmt, run: usize, out: &mut Vec<Diagnostic>) {
    push_with_fix(
        ctx,
        out,
        "E0531",
        format!("copy-paste detected: the same statement block repeats {run} times in a row"),
        statement.span,
        "replace the repeated block with a loop over a static range or extract a shared helper function",
        ("remove the duplicated statement in favor of a loop", ""),
    );
}

fn scan_block_inner(
    ctx: &Context<'_>,
    block: &Block,
    out: &mut Vec<Diagnostic>,
    seen: &mut BTreeSet<(u32, u32)>,
) {
    if !seen.insert((block.span.start(), block.span.end())) {
        return;
    }
    let mut last: Option<u64> = None;
    let mut run = 0_usize;
    let mut reported = false;
    for statement in &block.statements {
        let hash = stmt_hash(statement);
        if last == Some(hash) {
            run += 1;
        } else {
            last = Some(hash);
            run = 1;
            reported = false;
        }
        if run >= MIN_RUN && !reported {
            report_run(ctx, statement, run, out);
            reported = true;
        }
    }
    for statement in &block.statements {
        match &statement.kind {
            StmtKind::ForRange(for_range) => {
                scan_block_inner(ctx, &for_range.body, out, seen);
            }
            StmtKind::ForC(for_c) => scan_block_inner(ctx, &for_c.body, out, seen),
            StmtKind::While { body, .. } | StmtKind::Loop(body) => {
                scan_block_inner(ctx, body, out, seen);
            }
            StmtKind::Let(_) | StmtKind::Expr(_) => {}
        }
        walk::visit_stmt(statement, &mut |expr| match &expr.kind {
            ExprKind::If {
                then_branch,
                else_branch,
                ..
            } => {
                scan_block_inner(ctx, then_branch, out, seen);
                if let Some(ExprKind::Block(block)) = else_branch.as_deref().map(|b| &b.kind) {
                    scan_block_inner(ctx, block, out, seen);
                }
            }
            ExprKind::Block(block) => scan_block_inner(ctx, block, out, seen),
            ExprKind::Match { arms, .. } => {
                for arm in arms {
                    if let ExprKind::Block(block) = &arm.body.kind {
                        scan_block_inner(ctx, block, out, seen);
                    }
                }
            }
            _ => {}
        });
    }
}

fn scan_block(ctx: &Context<'_>, block: &Block, out: &mut Vec<Diagnostic>) {
    let mut seen = BTreeSet::new();
    scan_block_inner(ctx, block, out, &mut seen);
}

fn check_duplicate_functions(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let mut seen: BTreeMap<u64, String> = BTreeMap::new();
    let mut reported: BTreeSet<(u32, u32)> = BTreeSet::new();
    for item in ctx.program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        if function.name == "main" || function.name.starts_with("__bplus_test_") {
            continue;
        }
        let (hash, nodes) = block_hash(&function.body);
        if nodes < MIN_DUPLICATE_NODES {
            continue;
        }
        if let Some(first) = seen.get(&hash) {
            if reported.insert((item.span.start(), item.span.end())) {
                push_with_fix(
                    ctx,
                    out,
                    "E0531",
                    format!(
                        "function `{}` duplicates the body of `{first}` (identical structural BodyHash)",
                        function.name
                    ),
                    item.span,
                    "merge the cloned functions into one generic helper parameterized by the differing inputs",
                    (
                        "remove the duplicate function and call the shared helper",
                        "",
                    ),
                );
            }
        } else {
            seen.insert(hash, function.name.clone());
        }
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        if let ItemKind::Function(function) = &item.kind {
            scan_block(ctx, &function.body, out);
        }
    }
    for test in ctx.program.tests() {
        scan_block(ctx, &test.body, out);
    }
    check_duplicate_functions(ctx, out);
}
