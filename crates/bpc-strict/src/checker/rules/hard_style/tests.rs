use super::{Context, push};
use super::super::extended::walk;
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, Literal};

struct TestFacts {
    asserts: usize,
    tautologies: Vec<bpc_diagnostics::ByteSpan>,
    calls: usize,
}

fn call_name(expr: &Expr) -> Option<&str> {
    let ExprKind::Call { callee, .. } = &expr.kind else {
        return None;
    };
    match &callee.kind {
        ExprKind::Identifier(name) => Some(name.as_str()),
        _ => None,
    }
}

fn ignored_call(name: &str) -> bool {
    name == "assert"
        || name.starts_with("print")
        || name.starts_with("test_")
        || name == "str_concat"
}

fn tautology(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Literal(Literal::Bool(true)) => true,
        ExprKind::Paren(inner) => tautology(inner),
        ExprKind::Binary { op, left, right }
            if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) =>
        {
            left == right
        }
        _ => false,
    }
}

fn collect(expr: &Expr, facts: &mut TestFacts) {
    if let Some(name) = call_name(expr) {
        if name == "assert" {
            facts.asserts += 1;
            if let ExprKind::Call { args, .. } = &expr.kind
                && let Some(argument) = args.first()
                && tautology(argument)
            {
                facts.tautologies.push(expr.span);
            }
        } else if !ignored_call(name) {
            facts.calls += 1;
        }
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for test in ctx.program.tests() {
        let mut facts = TestFacts {
            asserts: 0,
            tautologies: Vec::new(),
            calls: 0,
        };
        walk::visit_block(&test.body, &mut |expr| collect(expr, &mut facts));
        if facts.asserts == 0 {
            push(
                ctx,
                out,
                "E0525",
                format!("test `{}` has no assert checks", test.name),
                test.body.span,
                "add `assert(actual == expected)` over the result of a real function call",
            );
            continue;
        }
        for span in &facts.tautologies {
            push(
                ctx,
                out,
                "E0525",
                format!("test `{}` contains a tautological assert", test.name),
                *span,
                "compare a real function result against an independent expected value instead of asserting a constant truth",
            );
        }
        if facts.tautologies.len() == facts.asserts {
            push(
                ctx,
                out,
                "E0525",
                format!("test `{}` only contains tautological asserts", test.name),
                test.body.span,
                "replace constant truths with `assert(actual == expected)` over a function call",
            );
        } else if facts.calls == 0 {
            push(
                ctx,
                out,
                "E0525",
                format!("test `{}` does not call any function under test", test.name),
                test.body.span,
                "call the function under test and assert its result",
            );
        }
    }
}
