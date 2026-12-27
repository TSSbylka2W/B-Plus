use super::super::extended::walk;
use super::{Context, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, FunctionItem, ItemKind, TypeExpr};
use std::collections::BTreeSet;

fn literal_constant(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Literal(_) => true,
        ExprKind::Paren(inner) => literal_constant(inner),
        ExprKind::Unary { operand: inner, .. } | ExprKind::Cast { operand: inner, .. } => {
            literal_constant(inner)
        }
        _ => false,
    }
}

fn is_void(ty: &TypeExpr) -> bool {
    matches!(ty, TypeExpr::Named(name) if name == "void")
}

struct StubFacts {
    params_used: BTreeSet<String>,
    returns: usize,
    literal_returns: usize,
}

fn collect_expr(expr: &Expr, params: &BTreeSet<String>, facts: &mut StubFacts) {
    if let ExprKind::Identifier(name) = &expr.kind
        && params.contains(name)
    {
        facts.params_used.insert(name.clone());
    }
    if let ExprKind::Return(Some(value)) = &expr.kind {
        facts.returns += 1;
        if literal_constant(value) {
            facts.literal_returns += 1;
        }
    }
}

fn tail_literal(block: &Block) -> Option<bool> {
    let last = block.statements.last()?;
    match &last.kind {
        bpc_parser::ast::StmtKind::Expr(expr) => {
            if matches!(expr.kind, ExprKind::Return(_)) {
                None
            } else {
                Some(literal_constant(expr))
            }
        }
        _ => None,
    }
}

fn is_stub(function: &FunctionItem) -> bool {
    if function.params.is_empty() || is_void(&function.return_type) {
        return false;
    }
    let params: BTreeSet<String> = function
        .params
        .iter()
        .map(|param| param.name.clone())
        .collect();
    let mut facts = StubFacts {
        params_used: BTreeSet::new(),
        returns: 0,
        literal_returns: 0,
    };
    walk::visit_block(&function.body, &mut |expr| {
        collect_expr(expr, &params, &mut facts);
    });
    let tail = tail_literal(&function.body);
    let all_literal =
        facts.returns > 0 && facts.literal_returns == facts.returns && tail != Some(false);
    let tail_only = facts.returns == 0 && tail == Some(true);
    if !facts.params_used.is_empty() {
        return false;
    }
    all_literal || tail_only
}

fn is_main(function: &FunctionItem) -> bool {
    function.name == "main"
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        if is_main(function) || !is_stub(function) {
            continue;
        }
        push(
            ctx,
            out,
            "E0526",
            format!(
                "function `{}` is a stub: it ignores every parameter and returns a literal constant",
                function.name
            ),
            item.span,
            "compute the result from the parameters or remove the stub",
        );
    }
}
