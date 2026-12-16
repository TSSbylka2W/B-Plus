use super::attrs::{
    StructAttrs, align_up, base_layout, parse_field_attrs, parse_struct_attrs, push_error,
};
use super::{FieldLayout, StructLayout};
use crate::ty::{IntKind, Ty, resolve_type};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{FieldDef, ItemKind, Program, StructItem};
use bpc_resolver::{DefId, DefKind, Resolution};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub struct Builder<'a> {
    resolution: &'a Resolution,
    file: &'a str,
    items: HashMap<DefId, (StructItem, ByteSpan)>,
    layouts: BTreeMap<DefId, StructLayout>,
    visiting: BTreeSet<DefId>,
    errors: Vec<Diagnostic>,
}

impl<'a> Builder<'a> {
    pub fn new(program: &'a Program, resolution: &'a Resolution, file: &'a str) -> Self {
        let mut items = HashMap::new();
        for item in program.items() {
            if let ItemKind::Struct(struct_item) = &item.kind
                && let Some(def) = struct_def(struct_item, resolution)
            {
                items.insert(def, (struct_item.clone(), item.span));
            }
        }
        Self {
            resolution,
            file,
            items,
            layouts: BTreeMap::new(),
            visiting: BTreeSet::new(),
            errors: Vec::new(),
        }
    }

    pub fn defs(&self) -> Vec<DefId> {
        self.items.keys().copied().collect()
    }

    pub fn finish(self) -> (BTreeMap<DefId, StructLayout>, Vec<Diagnostic>) {
        (self.layouts, self.errors)
    }

    pub fn compute(&mut self, def: DefId) -> Option<(u64, u64)> {
        if let Some(layout) = self.layouts.get(&def) {
            return Some((layout.size, layout.align));
        }
        if !self.visiting.insert(def) {
            self.error(
                "E0322",
                "recursive struct layout is not supported".to_owned(),
                self.span_of(def),
                "break the cycle with a reference or slice field",
            );
            return None;
        }
        let Some((item, item_span)) = self.items.get(&def).cloned() else {
            self.visiting.remove(&def);
            return None;
        };
        let attrs = parse_struct_attrs(&item.attributes, item_span, self.file, &mut self.errors);
        let native = !attrs.repr_c && !attrs.packed;
        let mut fields = Vec::with_capacity(item.fields.len());
        let mut cursor = 0_u64;
        let mut natural_align = 1_u64;
        for field in &item.fields {
            let Some((layout, next)) =
                self.field_layout(field, &attrs, native, cursor, &mut natural_align)
            else {
                self.visiting.remove(&def);
                return None;
            };
            fields.push(layout);
            cursor = next;
        }
        let base_align = if attrs.packed {
            1
        } else if native {
            natural_align.max(8)
        } else {
            natural_align.max(1)
        };
        let struct_align = self.struct_align(&attrs, base_align, item_span);
        let size = self.struct_size(&attrs, native, cursor, struct_align, item_span)?;
        let layout = StructLayout {
            def,
            size,
            align: if attrs.packed { 1 } else { struct_align },
            packed: attrs.packed,
            repr_c: attrs.repr_c,
            fields,
        };
        self.visiting.remove(&def);
        self.layouts.insert(def, layout.clone());
        Some((layout.size, layout.align))
    }

    fn field_layout(
        &mut self,
        field: &FieldDef,
        attrs: &StructAttrs,
        native: bool,
        cursor: u64,
        natural_align: &mut u64,
    ) -> Option<(FieldLayout, u64)> {
        let ty = resolve_type(&field.ty, self.resolution);
        let (layout_size, layout_align) = self.type_size(&ty, field.span)?;
        if native && ty != Ty::Int(IntKind::I64) {
            self.error(
                "E0323",
                "native struct fields must have type `i64`".to_owned(),
                field.span,
                "add #[repr(C)] or #[packed] to use other field types",
            );
        }
        let field_attrs = parse_field_attrs(&field.attributes, self.file, &mut self.errors);
        if attrs.packed && field_attrs.align.is_some() {
            self.error(
                "E0321",
                "#[align] is not allowed in a packed struct".to_owned(),
                field.span,
                "remove #[align] or the #[packed] attribute",
            );
        }
        let natural = if native { 8 } else { layout_align.max(1) };
        let size = if native { 8 } else { layout_size };
        let explicit = field_attrs.align.filter(|_| !attrs.packed);
        if let Some(value) = explicit
            && value < natural
        {
            self.error(
                "E0321",
                format!("#[align({value})] lowers natural alignment {natural}"),
                field.span,
                "use an alignment greater than or equal to the natural one",
            );
        }
        let field_align = if attrs.packed {
            1
        } else {
            explicit.map_or(natural, |value| value.max(natural))
        };
        let Some(offset) = align_up(cursor, field_align) else {
            self.overflow(field.span);
            return None;
        };
        let Some(next) = offset.checked_add(size) else {
            self.overflow(field.span);
            return None;
        };
        *natural_align = (*natural_align).max(field_align);
        let unaligned = natural > 1 && offset % natural != 0;
        let layout = FieldLayout {
            name: field.name.clone(),
            ty,
            offset,
            size,
            align: field_align,
            natural_align: natural,
            unaligned,
            span: field.span,
        };
        Some((layout, next))
    }

    fn type_size(&mut self, ty: &Ty, span: ByteSpan) -> Option<(u64, u64)> {
        match ty {
            Ty::Named(def) if self.items.contains_key(def) => self.compute(*def),
            Ty::Array { length, element } => {
                if let Some(count) = length {
                    let (size, align) = self.type_size(element, span)?;
                    let Some(total) = size.checked_mul(*count) else {
                        self.overflow(span);
                        return None;
                    };
                    if total == u64::MAX {
                        self.overflow(span);
                        return None;
                    }
                    Some((total, align))
                } else {
                    Some((16, 8))
                }
            }
            _ => {
                let (size, align) = base_layout(ty);
                if size == u64::MAX {
                    self.overflow(span);
                    return None;
                }
                Some((size, align))
            }
        }
    }

    fn struct_size(
        &mut self,
        attrs: &StructAttrs,
        native: bool,
        cursor: u64,
        struct_align: u64,
        span: ByteSpan,
    ) -> Option<u64> {
        if attrs.packed {
            return Some(cursor);
        }
        let raw = if native { cursor.max(8) } else { cursor };
        let Some(size) = align_up(raw, struct_align) else {
            self.overflow(span);
            return None;
        };
        Some(size)
    }

    fn struct_align(&mut self, attrs: &StructAttrs, base: u64, span: ByteSpan) -> u64 {
        let Some(value) = attrs.align else {
            return base;
        };
        if attrs.packed {
            return 1;
        }
        if value < base {
            self.error(
                "E0321",
                format!("#[align({value})] lowers natural alignment {base}"),
                span,
                "use an alignment greater than or equal to the natural one",
            );
            return base;
        }
        value
    }

    fn span_of(&self, def: DefId) -> ByteSpan {
        self.items
            .get(&def)
            .map_or(ByteSpan::saturating_new(0, 0), |(_, span)| *span)
    }

    fn overflow(&mut self, span: ByteSpan) {
        self.error(
            "E0322",
            "struct layout size overflows 64-bit size".to_owned(),
            span,
            "reduce the number or size of fields",
        );
    }

    fn error(&mut self, code: &str, message: String, span: ByteSpan, help: &str) {
        push_error(&mut self.errors, self.file, code, message, span, help);
    }
}

fn struct_def(item: &StructItem, resolution: &Resolution) -> Option<DefId> {
    let def = resolution.lookup_from_root(&item.name)?;
    if resolution.def(def)?.kind() == DefKind::StructType {
        Some(def)
    } else {
        None
    }
}
