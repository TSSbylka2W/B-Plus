use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{ExprKind, FunctionItem, ItemKind, TypeExpr};

fn collect_validators(ctx: &Context<'_>) -> Vec<String> {
    let mut validators = Vec::new();
    for item in ctx.program.items() {
        let functions: Vec<&FunctionItem> = match &item.kind {
            ItemKind::Function(function) => vec![function],
            ItemKind::Impl(implementation) => implementation.methods.iter().collect(),
            _ => Vec::new(),
        };
        for function in functions {
            if function.name.ends_with("_valid") {
                validators.push(function.name.clone());
            }
        }
    }
    validators.sort();
    validators.dedup();
    validators
}

fn calls(function: &FunctionItem, target: &str) -> bool {
    let mut found = false;
    walk::visit_block(&function.body, &mut |expr| {
        if let ExprKind::Call { callee, .. } = &expr.kind
            && let ExprKind::Identifier(name) = &callee.kind
            && name == target
        {
            found = true;
        }
    });
    found
}

fn matching_validator<'a>(name: &str, validators: &'a [String]) -> Option<&'a str> {
    if name.starts_with("mmio_") {
        let base = name
            .strip_suffix("_read")
            .or_else(|| name.strip_suffix("_write"))
            .unwrap_or(name);
        for validator in validators {
            let prefix = validator.strip_suffix("_valid").unwrap_or(validator);
            if !prefix.is_empty() && (base == prefix || name.starts_with(prefix)) {
                return Some(validator.as_str());
            }
        }
        return None;
    }
    if name.starts_with("mem_read_") || name.starts_with("mem_write_") {
        for validator in validators {
            let prefix = validator.strip_suffix("_valid").unwrap_or(validator);
            if !prefix.is_empty() && name == prefix {
                return Some(validator.as_str());
            }
        }
    }
    None
}

fn has_wrapper_param(function: &FunctionItem) -> bool {
    function.params.iter().any(|param| match &param.ty {
        TypeExpr::Reference(inner)
        | TypeExpr::MutableReference(inner)
        | TypeExpr::Plastic(inner) => matches!(inner.as_ref(), TypeExpr::Named(_)),
        _ => false,
    })
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let validators = collect_validators(ctx);
    if validators.is_empty() {
        return;
    }
    each_function(ctx.program, &mut |function, span| {
        if function.name.ends_with("_valid") || function.name.ends_with("_new") {
            return;
        }
        let is_mmio = function.name.starts_with("mmio_");
        let is_mem_wrapper = (function.name.starts_with("mem_read_")
            || function.name.starts_with("mem_write_"))
            && has_wrapper_param(function);
        if !is_mmio && !is_mem_wrapper {
            return;
        }
        let Some(validator) = matching_validator(&function.name, &validators) else {
            return;
        };
        if calls(function, validator) {
            return;
        }
        let help = format!(
            "add `if !{validator}(reg: reg) {{ return <error/none> }}` at the top of `{}`; validation only in `*_new` is insufficient because wrappers can be constructed or mutated without it",
            function.name
        );
        push(
            ctx,
            out,
            "E0581",
            format!(
                "hardware/MMIO access `{}` must call `{validator}` inside the operation itself",
                function.name
            ),
            span,
            &help,
        );
    });
}
