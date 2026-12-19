use super::walk;
use super::{Context, attribute_present};
use bpc_parser::ast::{Expr, ExprKind, FunctionItem, ItemKind};
use bpc_resolver::{DefId, DefKind};
use std::collections::{BTreeMap, BTreeSet};

const ALLOC: u8 = 1;
const IO: u8 = 2;
const GLOBAL: u8 = 4;
const FFI: u8 = 8;
const ALL: u8 = ALLOC | IO | GLOBAL | FFI;

#[derive(Default)]
struct Flow {
    effects: u8,
    callees: BTreeSet<DefId>,
}

pub(super) fn check_program(ctx: &Context<'_>, out: &mut Vec<bpc_diagnostics::Diagnostic>) {
    let mut functions: Vec<(&FunctionItem, bpc_diagnostics::ByteSpan)> = Vec::new();
    for item in ctx.program.items() {
        if let ItemKind::Function(function) = &item.kind {
            functions.push((function, item.span));
        }
    }
    let mut flows: BTreeMap<DefId, Flow> = BTreeMap::new();
    let mut ids: Vec<(DefId, &FunctionItem, bpc_diagnostics::ByteSpan)> = Vec::new();
    for (function, span) in functions {
        let Some(id) = function_id(ctx, &function.name) else {
            continue;
        };
        let flow = collect_flow(ctx, function);
        flows.insert(id, flow);
        ids.push((id, function, span));
    }
    for _ in 0..32 {
        let snapshot: BTreeMap<DefId, u8> =
            flows.iter().map(|(id, flow)| (*id, flow.effects)).collect();
        let mut changed = false;
        for flow in flows.values_mut() {
            let mut merged = flow.effects;
            for callee in &flow.callees {
                if let Some(effects) = snapshot.get(callee) {
                    merged |= *effects;
                }
            }
            if merged != flow.effects {
                flow.effects = merged;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for (id, function, span) in ids {
        let Some(flow) = flows.get(&id) else {
            continue;
        };
        let effects = flow.effects;
        if (attribute_present(&function.attributes, "pure")
            || function.attributes.iter().any(|a| a.name == "pure"))
            && effects & ALL != 0
        {
            report(ctx, out, function, span, effects & ALL, "pure");
        }
        if attribute_present(&function.attributes, "no_alloc") && effects & ALLOC != 0 {
            report(ctx, out, function, span, ALLOC, "no_alloc");
        }
        if attribute_present(&function.attributes, "no_io") && effects & IO != 0 {
            report(ctx, out, function, span, IO, "no_io");
        }
    }
    check_pipeline_passes(ctx, &flows, out);
}

fn call_allocates(ctx: &Context<'_>, callee: &Expr, flows: &BTreeMap<DefId, Flow>) -> bool {
    if let Some(name) = ctx
        .builtin_name(callee)
        .or_else(|| bare_name(callee).filter(|n| is_builtin(n)))
    {
        return builtin_effects(name) & ALLOC != 0;
    }
    if let Some((id, DefKind::Function)) = ctx.call_target(callee) {
        return flows.get(&id).is_some_and(|flow| flow.effects & ALLOC != 0);
    }
    if let Some(name) = bare_name(callee)
        && let Some(id) = function_id(ctx, name)
    {
        return flows.get(&id).is_some_and(|flow| flow.effects & ALLOC != 0);
    }
    false
}

fn check_pipeline_passes(
    ctx: &Context<'_>,
    flows: &BTreeMap<DefId, Flow>,
    out: &mut Vec<bpc_diagnostics::Diagnostic>,
) {
    for item in ctx.program.items() {
        let ItemKind::Pipeline(pipeline) = &item.kind else {
            continue;
        };
        for pass in &pipeline.passes {
            let mut hit = None;
            for statement in &pass.statements {
                walk::visit_stmt(statement, &mut |expr| {
                    if hit.is_some() {
                        return;
                    }
                    if let ExprKind::Call { callee, .. } = &expr.kind
                        && call_allocates(ctx, callee, flows)
                    {
                        hit = Some(expr.span);
                    }
                });
            }
            if let Some(span) = hit {
                ctx.report(
                    out,
                    "E0513",
                    format!(
                        "pipeline pass `{}` allocates memory; passes are `no_alloc` by default",
                        pass.name
                    ),
                    span,
                    "move allocations to resource setup or keep passes allocation-free",
                );
            }
        }
    }
}

fn report(
    ctx: &Context<'_>,
    out: &mut Vec<bpc_diagnostics::Diagnostic>,
    function: &FunctionItem,
    span: bpc_diagnostics::ByteSpan,
    effects: u8,
    attribute: &str,
) {
    let mut names = Vec::new();
    if effects & ALLOC != 0 {
        names.push("allocation");
    }
    if effects & IO != 0 {
        names.push("I/O");
    }
    if effects & GLOBAL != 0 {
        names.push("global-state");
    }
    if effects & FFI != 0 {
        names.push("FFI");
    }
    ctx.report(
        out,
        "E0513",
        format!(
            "function `{}` is declared `{attribute}` but performs {}",
            function.name,
            names.join(", ")
        ),
        span,
        "remove the effectful operation or drop the effect promise",
    );
}

fn collect_flow(ctx: &Context<'_>, function: &FunctionItem) -> Flow {
    let mut flow = Flow::default();
    walk::visit_block(&function.body, &mut |expr| match &expr.kind {
        ExprKind::Call { callee, .. } => {
            if let Some(name) = ctx
                .builtin_name(callee)
                .or_else(|| bare_name(callee).filter(|n| is_builtin(n)))
            {
                flow.effects |= builtin_effects(name);
                return;
            }
            if let Some((id, DefKind::Function)) = ctx.call_target(callee) {
                flow.callees.insert(id);
            } else if let Some(name) = bare_name(callee)
                && let Some(id) = function_id(ctx, name)
            {
                flow.callees.insert(id);
            }
        }
        ExprKind::Identifier(name) => {
            if let Some(id) = reference_target(ctx, expr.span)
                && ctx
                    .resolution
                    .def(id)
                    .is_some_and(|def| def.kind() == DefKind::Global)
            {
                flow.effects |= GLOBAL;
                let _ = name;
            }
        }
        _ => {}
    });
    flow
}

fn reference_target(ctx: &Context<'_>, span: bpc_diagnostics::ByteSpan) -> Option<DefId> {
    ctx.resolution
        .references()
        .iter()
        .find_map(|reference| (reference.span() == span).then_some(reference.target()))
}

fn function_id(ctx: &Context<'_>, name: &str) -> Option<DefId> {
    ctx.resolution
        .defs()
        .iter()
        .find_map(|def| (def.kind() == DefKind::Function && def.name() == name).then_some(def.id()))
}

fn bare_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name.as_str()),
        _ => None,
    }
}

fn is_builtin(name: &str) -> bool {
    builtin_effects(name) != 0
        || matches!(
            name,
            "len"
                | "strlen"
                | "strcmp"
                | "abs_i64"
                | "min_i64"
                | "max_i64"
                | "mem_const_eq"
                | "mem_copy"
                | "mem_set"
                | "mem_read_u8"
                | "mem_write_u8"
                | "mem_read_i64"
                | "mem_write_i64"
                | "mem_free"
                | "mem_free_secret"
                | "mem_mark_secret"
                | "atomic_load"
                | "atomic_store"
                | "atomic_add"
                | "atomic_cas"
                | "atomic_fence"
                | "mutex_lock"
                | "mutex_unlock"
                | "assert"
        )
}

fn builtin_effects(name: &str) -> u8 {
    if matches!(
        name,
        "mem_alloc"
            | "mem_alloc_zeroed"
            | "__bpc_arena_alloc"
            | "str_concat"
            | "i64_to_string"
            | "thread_spawn"
    ) {
        return ALLOC;
    }
    if matches!(name, "dll_open" | "dll_sym" | "c_call") {
        return FFI | IO;
    }
    if name.starts_with("print")
        || name == "read_i64"
        || name.starts_with("file_")
        || matches!(name, "read_file" | "write_file" | "append_file")
        || name.starts_with("net_")
        || name.starts_with("io_uring_")
        || matches!(name, "thread_join")
    {
        return IO;
    }
    if matches!(name, "cap_global") {
        return GLOBAL;
    }
    0
}
