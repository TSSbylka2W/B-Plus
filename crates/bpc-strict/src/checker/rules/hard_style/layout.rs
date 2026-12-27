use super::{Context, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Attribute, ItemKind, Program};
use bpc_resolver::DefKind;

const CACHE_LINE: u64 = 64;
const MIN_HOT_BYTES: u64 = 32;

fn attribute<'a>(attributes: &'a [Attribute], name: &str) -> Option<&'a Attribute> {
    attributes.iter().find(|attribute| attribute.name == name)
}

fn layout_attributes(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        matches!(
            attribute.name.as_str(),
            "align" | "packed" | "repr" | "cache_line" | "hot_path"
        )
    })
}

fn uses_in_array_or_loop(program: &Program, name: &str) -> bool {
    let mut in_aggregate = false;
    for item in program.items() {
        match &item.kind {
            ItemKind::Struct(structure) => {
                for field in &structure.fields {
                    if field.ty.render().contains(name)
                        && matches!(field.ty, bpc_parser::ast::TypeExpr::Array { .. })
                    {
                        in_aggregate = true;
                    }
                }
            }
            ItemKind::Function(function) => {
                let has_loop = function.body.statements.iter().any(|statement| {
                    !matches!(
                        statement.kind,
                        bpc_parser::ast::StmtKind::Let(_) | bpc_parser::ast::StmtKind::Expr(_)
                    )
                });
                for statement in &function.body.statements {
                    if let bpc_parser::ast::StmtKind::Let(let_stmt) = &statement.kind
                        && let Some(ty) = &let_stmt.ty
                        && matches!(ty, bpc_parser::ast::TypeExpr::Array { .. })
                        && ty.render().contains(name)
                    {
                        in_aggregate = true;
                    }
                }
                if has_loop && function.body.span.start() < 0x8000_0000 {
                    let _ = function
                        .params
                        .iter()
                        .any(|param| param.ty.render().contains(name));
                }
            }
            _ => {}
        }
    }
    in_aggregate
}

fn fields_unsorted(fields: &[bpc_typecheck::FieldLayout]) -> bool {
    fields.windows(2).any(|pair| pair[0].align < pair[1].align)
}

fn has_holes(fields: &[bpc_typecheck::FieldLayout]) -> bool {
    let mut cursor = 0_u64;
    for field in fields {
        if field.offset > cursor {
            return true;
        }
        cursor = cursor.max(field.offset.saturating_add(field.size));
    }
    false
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        let ItemKind::Struct(structure) = &item.kind else {
            continue;
        };
        if attribute(&structure.attributes, "packed").is_some()
            || attribute(&structure.attributes, "repr")
                .is_some_and(|attr| attr.arg.as_deref() == Some("C"))
        {
            continue;
        }
        let Some(def) = ctx
            .resolution
            .defs_named(&structure.name)
            .find(|def| def.kind() == DefKind::StructType)
        else {
            continue;
        };
        let Some(layout) = ctx.checked.layouts().struct_layout(def.id()) else {
            continue;
        };
        if layout.size <= MIN_HOT_BYTES {
            continue;
        }
        let hot = layout_attributes(&structure.attributes)
            || uses_in_array_or_loop(ctx.program, &structure.name);
        if !hot {
            continue;
        }
        let ragged = layout.size % CACHE_LINE != 0;
        let holes = has_holes(&layout.fields);
        let unsorted = fields_unsorted(&layout.fields);
        if !(ragged || holes || unsorted) {
            continue;
        }
        let reason = if unsorted {
            "fields are ordered small-to-large and leave padding holes"
        } else if holes {
            "field ordering leaves internal padding holes"
        } else {
            "size is not a multiple of the 64-byte cache line"
        };
        let hint = if unsorted || holes {
            "reorder fields from largest alignment to smallest and add explicit padding to a 64-byte cache-line multiple"
        } else {
            "add explicit padding so the hot struct occupies whole 64-byte cache lines"
        };
        push(
            ctx,
            out,
            "E0538",
            format!(
                "hot struct `{}` is {} bytes: {reason}",
                structure.name, layout.size
            ),
            item.span,
            hint,
        );
    }
}
