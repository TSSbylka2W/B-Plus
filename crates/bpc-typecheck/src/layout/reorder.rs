use super::FieldLayout;
use super::attrs::{StructAttrs, align_up};
use super::builder::Builder;
use crate::ty::resolve_type;
use bpc_parser::ast::FieldDef;
use bpc_resolver::Resolution;
use std::collections::HashMap;

pub(super) fn layout_fields(
    builder: &mut Builder<'_>,
    resolution: &Resolution,
    fields: &[FieldDef],
    natural_align: &mut u64,
    hot: &HashMap<String, u64>,
) -> Option<(Vec<FieldLayout>, u64)> {
    let mut pending = Vec::with_capacity(fields.len());
    for field in fields {
        let ty = resolve_type(&field.ty, resolution);
        let (size, align) = builder.type_size(&ty, field.span)?;
        let align = align.max(1);
        *natural_align = (*natural_align).max(align);
        pending.push((field, ty, size, align));
    }
    let mut order: Vec<usize> = (0..pending.len()).collect();
    order.sort_by(|left, right| {
        let first = &pending[*left];
        let second = &pending[*right];
        second
            .2
            .cmp(&first.2)
            .then_with(|| second.3.cmp(&first.3))
            .then_with(|| {
                let left_hot = hot.get(&first.0.name).copied().unwrap_or(0);
                let right_hot = hot.get(&second.0.name).copied().unwrap_or(0);
                right_hot.cmp(&left_hot)
            })
            .then_with(|| left.cmp(right))
    });
    let mut offsets = vec![0_u64; pending.len()];
    let mut cursor = 0_u64;
    for index in order {
        let (field, _, size, align) = &pending[index];
        let Some(offset) = align_up(cursor, *align) else {
            builder.overflow(field.span);
            return None;
        };
        let Some(next) = offset.checked_add(*size) else {
            builder.overflow(field.span);
            return None;
        };
        offsets[index] = offset;
        cursor = next;
    }
    let mut result = Vec::with_capacity(pending.len());
    for (index, (field, ty, size, align)) in pending.into_iter().enumerate() {
        result.push(FieldLayout {
            name: field.name.clone(),
            ty,
            offset: offsets[index],
            size,
            align,
            natural_align: align,
            unaligned: false,
            span: field.span,
        });
    }
    Some((result, cursor))
}

pub(super) fn reorderable(attrs: &StructAttrs, is_view: bool, fields: &[FieldDef]) -> bool {
    !is_view
        && !attrs.repr_c
        && !attrs.packed
        && attrs.align.is_none()
        && attrs.field_size.is_none()
        && !attrs.gpu_layout
        && fields
            .iter()
            .all(|field| field.offset.is_none() && field.attributes.is_empty())
}
