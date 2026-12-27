use super::super::extended::walk;
use super::{Context, is_gpu, is_hot, push, push_insert_fix};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{Block, FunctionItem, ItemKind, StmtKind, TypeExpr};
use bpc_typecheck::Ty;
use std::collections::{BTreeMap, BTreeSet};

fn base_name(name: &str) -> &str {
    name.split_once('<').map_or(name, |(base, _)| base)
}

fn type_names(ty: &TypeExpr, out: &mut BTreeSet<String>) {
    match ty {
        TypeExpr::Named(name) => {
            out.insert(base_name(name).to_owned());
        }
        TypeExpr::Range { base, .. } => {
            out.insert(base.clone());
        }
        TypeExpr::Array { element, .. } => type_names(element, out),
        TypeExpr::Reference(inner)
        | TypeExpr::MutableReference(inner)
        | TypeExpr::Plastic(inner)
        | TypeExpr::Pointer(inner) => type_names(inner, out),
        TypeExpr::Function { params, ret } => {
            for param in params {
                type_names(param, out);
            }
            type_names(ret, out);
        }
    }
}

fn is_vector_name(name: &str) -> bool {
    let base = base_name(name);
    if base == "BitPlane" {
        return true;
    }
    let Some((element, lanes)) = name.split_once('x') else {
        return false;
    };
    matches!(
        element,
        "u8" | "u16" | "u32" | "u64" | "i8" | "i16" | "i32" | "i64" | "f32" | "f64"
    ) && lanes.chars().all(|ch| ch.is_ascii_digit())
        && !lanes.is_empty()
}

fn type_is_anonymous_buffer(ty: &TypeExpr) -> bool {
    match ty {
        TypeExpr::Array { .. } => true,
        TypeExpr::Named(name) => {
            let base = base_name(name);
            base == "Bytes" || is_vector_name(name)
        }
        TypeExpr::Reference(inner) | TypeExpr::MutableReference(inner) => {
            type_is_anonymous_buffer(inner)
        }
        _ => false,
    }
}

fn repr_align_64(raw: &str) -> bool {
    let compact: String = raw.chars().filter(|ch| !ch.is_whitespace()).collect();
    let Some(start) = compact.find("align(") else {
        return false;
    };
    let rest = &compact[start + "align(".len()..];
    let Some(end) = rest.find(')') else {
        return false;
    };
    rest[..end].parse::<u64>().is_ok_and(|value| value >= 64)
}

fn has_align_64(attributes: &[bpc_parser::ast::Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        if attribute.name == "align" {
            return attribute
                .arg
                .as_deref()
                .and_then(|raw| raw.replace('_', "").parse::<u64>().ok())
                .is_some_and(|value| value >= 64);
        }
        if attribute.name == "repr" {
            return attribute.arg.as_deref().is_some_and(repr_align_64);
        }
        false
    })
}

fn collect_expr_cast(expr: &bpc_parser::ast::Expr, names: &mut BTreeSet<String>) {
    match &expr.kind {
        bpc_parser::ast::ExprKind::StructLiteral { name, .. } => {
            names.insert(base_name(name).to_owned());
        }
        bpc_parser::ast::ExprKind::Cast { target, .. } => type_names(target, names),
        _ => {}
    }
}

fn block_let_names(block: &Block, names: &mut BTreeSet<String>, buffers: &mut Vec<String>) {
    for statement in &block.statements {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(ty) = &let_stmt.ty {
                    type_names(ty, names);
                    if unaligned_anonymous_buffer(ty) {
                        buffers.push(let_stmt.name.clone());
                    }
                }
                if let Some(init) = &let_stmt.init {
                    walk::visit_expr(init, &mut |expr| collect_expr_cast(expr, names));
                }
            }
            StmtKind::Expr(expr) => {
                walk::visit_expr(expr, &mut |inner| collect_expr_cast(inner, names));
            }
            StmtKind::ForRange(for_range) => {
                block_let_names(&for_range.body, names, buffers);
            }
            StmtKind::ForC(for_c) => {
                block_let_names(&for_c.body, names, buffers);
            }
            StmtKind::While { body, .. } | StmtKind::Loop(body) => {
                block_let_names(body, names, buffers);
            }
        }
    }
}

fn uses_simd(ctx: &Context<'_>, block: &Block, function: &FunctionItem) -> bool {
    if function
        .params
        .iter()
        .any(|param| type_has_vector(&param.ty))
        || type_has_vector(&function.return_type)
    {
        return true;
    }
    let mut found = false;
    walk::visit_block(block, &mut |expr| {
        if matches!(ctx.checked.ty_of_expr(expr), Some(Ty::Vector { .. })) {
            found = true;
        }
    });
    found
}

fn type_has_vector(ty: &TypeExpr) -> bool {
    match ty {
        TypeExpr::Named(name) => is_vector_name(name),
        TypeExpr::Array { element, .. } => type_has_vector(element),
        TypeExpr::Reference(inner)
        | TypeExpr::MutableReference(inner)
        | TypeExpr::Plastic(inner)
        | TypeExpr::Pointer(inner) => type_has_vector(inner),
        _ => false,
    }
}

fn unaligned_anonymous_buffer(ty: &TypeExpr) -> bool {
    type_is_anonymous_buffer(ty) && bpc_parser::alignment_of(ty).is_none_or(|align| align < 64)
}

fn check_function(
    ctx: &Context<'_>,
    function: &FunctionItem,
    item_span: ByteSpan,
    structs: &BTreeMap<String, (ByteSpan, bool)>,
    referenced: &mut BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    let mut names = BTreeSet::new();
    let mut buffers = Vec::new();
    for param in &function.params {
        type_names(&param.ty, &mut names);
        type_names(&function.return_type, &mut names);
        if unaligned_anonymous_buffer(&param.ty) {
            buffers.push(param.name.clone());
        }
    }
    block_let_names(&function.body, &mut names, &mut buffers);
    let simd = uses_simd(ctx, &function.body, function);
    let relevant = is_hot(function) || is_gpu(function) || simd;
    if !relevant {
        return;
    }
    for name in &names {
        if structs.contains_key(name) {
            referenced.insert(name.clone());
        }
    }
    if buffers.is_empty() {
        return;
    }
    let message = format!(
        "function `{}` uses unaligned buffers in a hot/GPU/SIMD context: {}",
        function.name,
        buffers.join(", ")
    );
    push(
        ctx,
        out,
        "E0522",
        message,
        item_span,
        "wrap each anonymous buffer type as Aligned<64, T> or move it into a #[align(64)] struct; attributes cannot align function parameters or locals",
    );
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let mut structs: BTreeMap<String, (ByteSpan, bool)> = BTreeMap::new();
    for item in ctx.program.items() {
        if let ItemKind::Struct(struct_item) = &item.kind {
            structs.insert(
                struct_item.name.clone(),
                (item.span, has_align_64(&struct_item.attributes)),
            );
        }
    }
    let mut referenced = BTreeSet::new();
    for item in ctx.program.items() {
        if let ItemKind::Function(function) = &item.kind {
            check_function(ctx, function, item.span, &structs, &mut referenced, out);
        }
    }
    for (name, (span, aligned)) in &structs {
        if referenced.contains(name) && !aligned {
            push_insert_fix(
                ctx,
                out,
                "E0522",
                format!(
                    "struct `{name}` participates in hot-path, GPU, or SIMD work but is not 64-byte aligned"
                ),
                *span,
                "add #[align(64)] to the struct so each cache line access is aligned",
                ("add #[align(64)]", "#[align(64)]\n", span.start()),
            );
        }
    }
}
