use super::super::extended::walk;
use super::{Context, push};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{Block, Expr, ExprKind, FunctionItem, ItemKind};
use std::collections::BTreeMap;

fn garbage_param(name: &str) -> bool {
    name.chars().count() <= 1
        || matches!(
            name,
            "xs" | "tmp" | "buf" | "ptr" | "arg" | "val" | "res" | "data_ptr"
        )
}

fn public_function(function: &FunctionItem) -> bool {
    function.public || function.exported
}

fn documented(function: &FunctionItem) -> bool {
    function
        .attributes
        .iter()
        .any(|attribute| attribute.name == "pure" || attribute.name == "needs")
}

fn find_name<'a>(
    callee: &Expr,
    functions: &'a BTreeMap<String, &'a FunctionItem>,
) -> Option<&'a FunctionItem> {
    let ExprKind::Identifier(name) = &callee.kind else {
        return None;
    };
    functions.get(name).copied()
}

fn check_call(
    ctx: &Context<'_>,
    expr: &Expr,
    functions: &BTreeMap<String, &FunctionItem>,
    out: &mut Vec<Diagnostic>,
) {
    let ExprKind::Call { callee, args } = &expr.kind else {
        return;
    };
    if args.len() < 3 {
        return;
    }
    let requirement = find_name(callee, functions).map_or_else(
        || match &callee.kind {
            ExprKind::Identifier(name) => bpc_resolver::builtin_parameters(name)
                .filter(|parameters| parameters.len() >= 3)
                .map(|parameters| (name.clone(), parameters.len())),
            _ => None,
        },
        |target| (target.params.len() >= 3).then(|| (target.name.clone(), target.params.len())),
    );
    let Some((name, parameter_count)) = requirement else {
        return;
    };
    let complete_named = expr
        .named_arguments
        .as_ref()
        .is_some_and(|names| names.len() == args.len() && names.iter().all(Option::is_some));
    if !complete_named {
        push(
            ctx,
            out,
            "E0523",
            format!(
                "call to `{name}` with {parameter_count} arguments must use named arguments `param: value`"
            ),
            expr.span,
            "write every argument as `param: value` so the call is self-documenting",
        );
    }
}

fn walk_block(
    ctx: &Context<'_>,
    block: &Block,
    functions: &BTreeMap<String, &FunctionItem>,
    out: &mut Vec<Diagnostic>,
) {
    walk::visit_block(block, &mut |expr| check_call(ctx, expr, functions, out));
}

fn check_params(
    ctx: &Context<'_>,
    function: &FunctionItem,
    span: ByteSpan,
    out: &mut Vec<Diagnostic>,
) {
    if function.params.len() < 3 {
        return;
    }
    let bad: Vec<&str> = function
        .params
        .iter()
        .filter(|param| garbage_param(&param.name))
        .map(|param| param.name.as_str())
        .collect();
    if !bad.is_empty() {
        push(
            ctx,
            out,
            "E0523",
            format!(
                "function `{}` uses unclear parameter name(s): {}",
                function.name,
                bad.join(", ")
            ),
            span,
            "rename parameters to descriptive domain words (`length`, `buffer_view`, `packet_index`)",
        );
    }
}

fn check_public(
    ctx: &Context<'_>,
    function: &FunctionItem,
    span: ByteSpan,
    out: &mut Vec<Diagnostic>,
) {
    if public_function(function) && !documented(function) {
        push(
            ctx,
            out,
            "E0523",
            format!(
                "public function `{}` must declare `pure` or `needs {{ ... }}`",
                function.name
            ),
            span,
            "mark the function `pure fn` or declare its capabilities with `needs { ... }`",
        );
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let mut functions: BTreeMap<String, &FunctionItem> = BTreeMap::new();
    for item in ctx.program.items() {
        if let ItemKind::Function(function) = &item.kind {
            functions.insert(function.name.clone(), function);
        }
    }
    for item in ctx.program.items() {
        if let ItemKind::Function(function) = &item.kind {
            check_params(ctx, function, item.span, out);
            check_public(ctx, function, item.span, out);
            walk_block(ctx, &function.body, &functions, out);
        }
    }
    for test in ctx.program.tests() {
        walk_block(ctx, &test.body, &functions, out);
    }
}
