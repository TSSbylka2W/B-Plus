use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{Block, ExprKind};

struct CallSite {
    name: String,
    start: u32,
    span: ByteSpan,
}

fn collect_calls(block: &Block) -> Vec<CallSite> {
    let mut calls = Vec::new();
    walk::visit_block(block, &mut |expr| {
        if let ExprKind::Call { callee, .. } = &expr.kind
            && let ExprKind::Identifier(name) = &callee.kind
            && (name.ends_with("_ensure") || name.ends_with("_unchecked"))
        {
            calls.push(CallSite {
                name: name.clone(),
                start: expr.span.start(),
                span: expr.span,
            });
        }
    });
    calls
}

fn check_block(ctx: &Context<'_>, block: &Block, out: &mut Vec<Diagnostic>) {
    let calls = collect_calls(block);
    for call in &calls {
        if !call.name.ends_with("_unchecked") {
            continue;
        }
        let guarded = calls
            .iter()
            .any(|candidate| candidate.name.ends_with("_ensure") && candidate.start < call.start);
        if guarded {
            continue;
        }
        push(
            ctx,
            out,
            "E0557",
            format!(
                "call to `{}` has no preceding `*_ensure` capacity guard in this function",
                call.name
            ),
            call.span,
            "call the matching `*_ensure` guard once at the top of the function before any `*_unchecked` writes",
        );
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _span| {
        check_block(ctx, &function.body, out);
    });
    for test in ctx.program.tests() {
        check_block(ctx, &test.body, out);
    }
}
