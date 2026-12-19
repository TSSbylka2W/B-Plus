mod types;

use super::{FieldLayout, LayoutEngine, StructLayout};
use bpc_diagnostics::ByteSpan;
use bpc_resolver::{DefId, Resolution};
use std::collections::{BTreeMap, BTreeSet};
use types::align_up;

pub struct GpuIssue {
    pub code: &'static str,
    pub message: String,
    pub span: ByteSpan,
    pub help: &'static str,
}

pub fn validate_gpu_struct(
    layouts: &LayoutEngine,
    resolution: &Resolution,
    def: DefId,
    span: ByteSpan,
) -> Vec<GpuIssue> {
    let mut validator = Validator {
        layouts,
        resolution,
        issues: Vec::new(),
        cache: BTreeMap::new(),
        failed: BTreeSet::new(),
        visiting: BTreeSet::new(),
    };
    validator.check_struct(def, span, true);
    validator.issues
}

struct Validator<'a> {
    layouts: &'a LayoutEngine,
    resolution: &'a Resolution,
    issues: Vec<GpuIssue>,
    cache: BTreeMap<DefId, (u64, u64)>,
    failed: BTreeSet<DefId>,
    visiting: BTreeSet<DefId>,
}

impl Validator<'_> {
    fn issue(&mut self, code: &'static str, message: String, span: ByteSpan, help: &'static str) {
        self.issues.push(GpuIssue {
            code,
            message,
            span,
            help,
        });
    }

    fn def_name(&self, def: DefId) -> String {
        self.resolution
            .def(def)
            .map_or_else(|| "?".to_owned(), |item| item.name().to_owned())
    }

    fn check_struct(&mut self, def: DefId, span: ByteSpan, top: bool) -> Option<(u64, u64)> {
        if let Some(cached) = self.cache.get(&def) {
            return Some(*cached);
        }
        if self.failed.contains(&def) || !self.visiting.insert(def) {
            return None;
        }
        let name = self.def_name(def);
        let Some(layout) = self.layouts.struct_layout(def).cloned() else {
            self.issue(
                "E0327",
                format!("GPU resource struct `{name}` has no computed layout"),
                span,
                "declare the struct with #[repr(C)]",
            );
            self.failed.insert(def);
            self.visiting.remove(&def);
            return None;
        };
        if !self.check_attrs(&name, &layout, span) {
            self.failed.insert(def);
            self.visiting.remove(&def);
            return None;
        }
        let mut ok = true;
        let mut complete = true;
        let mut cursor = 0_u64;
        let mut natural_align = 1_u64;
        for field in &layout.fields {
            let Some((size, align)) = self.type_info(&field.ty, field.span) else {
                ok = false;
                complete = false;
                break;
            };
            ok &= self.check_field(field, size, align, cursor);
            let offset = align_up(cursor, align).unwrap_or(u64::MAX);
            cursor = offset.saturating_add(size);
            natural_align = natural_align.max(align);
        }
        let natural_size = align_up(cursor, natural_align).unwrap_or(u64::MAX);
        if complete {
            ok &= self.check_metrics(&name, &layout, span, natural_size, natural_align);
            if top {
                ok &= self.check_top_size(&name, &layout, span);
            }
        }
        self.visiting.remove(&def);
        if !ok {
            self.failed.insert(def);
            return None;
        }
        self.cache.insert(def, (natural_size, natural_align));
        Some((natural_size, natural_align))
    }

    fn check_attrs(&mut self, name: &str, layout: &StructLayout, span: ByteSpan) -> bool {
        if layout.packed {
            self.issue(
                "E0325",
                format!("packed struct `{name}` cannot be used in a GPU resource"),
                span,
                "remove #[packed] and use #[repr(C)] with natural GPU alignment",
            );
            return false;
        }
        if !layout.repr_c {
            self.issue(
                "E0327",
                format!("GPU resource struct `{name}` must use #[repr(C)]"),
                span,
                "add #[repr(C)] to the struct",
            );
            return false;
        }
        true
    }

    fn check_field(&mut self, field: &FieldLayout, size: u64, align: u64, cursor: u64) -> bool {
        let mut ok = true;
        let expected_offset = align_up(cursor, align).unwrap_or(u64::MAX);
        if field.offset < cursor {
            self.issue(
                "E0327",
                format!(
                    "GPU field `{}` at offset {} overlaps the previous field",
                    field.name, field.offset
                ),
                field.span,
                "reorder or resize fields so GPU fields never overlap",
            );
            ok = false;
        } else if field.offset != expected_offset {
            self.issue(
                "E0327",
                format!(
                    "GPU field `{}` offset {} does not match HLSL layout offset {expected_offset}",
                    field.name, field.offset
                ),
                field.span,
                "remove custom #[align] attributes from GPU structs",
            );
            ok = false;
        }
        if field.size != size {
            self.issue(
                "E0327",
                format!(
                    "GPU field `{}` size {} does not match HLSL layout size {size}",
                    field.name, field.size
                ),
                field.span,
                "use scalar, array and struct field types supported by HLSL",
            );
            ok = false;
        }
        if align != field.align {
            self.issue(
                "E0327",
                format!(
                    "GPU field `{}` alignment {} does not match HLSL natural alignment {align}",
                    field.name, field.align
                ),
                field.span,
                "remove custom #[align] attributes from GPU structs",
            );
            ok = false;
        }
        ok
    }

    fn check_metrics(
        &mut self,
        name: &str,
        layout: &StructLayout,
        span: ByteSpan,
        natural_size: u64,
        natural_align: u64,
    ) -> bool {
        let align_ok = layout.align == natural_align;
        if !align_ok {
            self.issue(
                "E0327",
                format!(
                    "GPU struct `{name}` alignment {} does not match natural alignment {natural_align}",
                    layout.align
                ),
                span,
                "remove #[align] from GPU structs",
            );
        }
        let size_ok = layout.size == natural_size;
        if !size_ok {
            self.issue(
                "E0327",
                format!(
                    "GPU struct `{name}` size {} does not match HLSL layout size {natural_size}",
                    layout.size
                ),
                span,
                "remove #[align] from GPU structs",
            );
        }
        align_ok && size_ok
    }

    fn check_top_size(&mut self, name: &str, layout: &StructLayout, span: ByteSpan) -> bool {
        if layout.size == 0 {
            self.issue(
                "E0327",
                format!("GPU structured buffer element `{name}` has zero size"),
                span,
                "add fields so the element occupies at least 16 bytes",
            );
            return false;
        }
        if !layout.size.is_multiple_of(16) {
            self.issue(
                "E0327",
                format!(
                    "GPU structured buffer element `{name}` size {} is not a multiple of 16 bytes",
                    layout.size
                ),
                span,
                "pad the struct to a multiple of 16 bytes with natural fields",
            );
            return false;
        }
        true
    }
}
