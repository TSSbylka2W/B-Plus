use super::Context;
use super::effects::{Flow, function_id, reference_target};
use super::effects_builtins::{builtin_guard_impure, is_builtin};
use super::walk;
use bpc_parser::ast::{Expr, ExprKind, ItemKind, StateMember};
use bpc_resolver::{DefId, DefKind};
use std::collections::BTreeMap;

pub(super) fn check_guards(
    ctx: &Context<'_>,
    flows: &BTreeMap<DefId, Flow>,
    out: &mut Vec<bpc_diagnostics::Diagnostic>,
) {
    for item in ctx.program.items() {
        let ItemKind::State(state) = &item.kind else {
            continue;
        };
        for member in &state.members {
            let StateMember::Transition(transition) = member else {
                continue;
            };
            let Some(guard) = &transition.guard else {
                continue;
            };
            if !guard_is_impure(ctx, guard, flows) {
                continue;
            }
            ctx.report(
                out,
                "E0458",
                format!(
                    "guard of transition `{}` in state `{}` is impure",
                    transition.event, state.name
                ),
                guard.span,
                "move side effects into the transition body or use a pure guard expression",
            );
        }
    }
}

fn guard_is_impure(ctx: &Context<'_>, guard: &Expr, flows: &BTreeMap<DefId, Flow>) -> bool {
    let mut impure = false;
    walk::visit_expr(guard, &mut |expr| {
        if impure {
            return;
        }
        impure = match &expr.kind {
            ExprKind::Assign { .. } => true,
            ExprKind::Identifier(_) => reference_target(ctx, expr.span).is_some_and(|id| {
                ctx.resolution
                    .def(id)
                    .is_some_and(|def| def.kind() == DefKind::Global)
            }),
            ExprKind::Call { callee, .. } => call_is_impure(ctx, callee, flows),
            _ => false,
        };
    });
    impure
}

fn call_is_impure(ctx: &Context<'_>, callee: &Expr, flows: &BTreeMap<DefId, Flow>) -> bool {
    if let Some((id, kind)) = ctx.call_target(callee) {
        let Some(def) = ctx.resolution.def(id) else {
            return false;
        };
        return match kind {
            DefKind::BuiltinFunction => builtin_guard_impure(def.name()),
            DefKind::Function => flows.get(&id).is_none_or(|flow| flow.impure),
            DefKind::EnumVariant | DefKind::StructType | DefKind::EnumType => false,
            _ => true,
        };
    }
    if let Some(name) = bare_name(callee) {
        if is_builtin(name) {
            return builtin_guard_impure(name);
        }
        if let Some(id) = function_id(ctx, name) {
            return flows.get(&id).is_none_or(|flow| flow.impure);
        }
    }
    false
}

fn bare_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name.as_str()),
        _ => None,
    }
}
