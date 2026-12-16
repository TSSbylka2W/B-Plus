use super::Validator;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_resolver::{DefId, DefKind};

impl Validator<'_> {
    pub(super) fn type_info(&mut self, ty: &Ty, span: ByteSpan) -> Option<(u64, u64)> {
        match ty {
            Ty::Int(kind) if kind.is_big_endian() => {
                self.issue(
                    "E0326",
                    format!(
                        "big-endian type `{}` is not allowed in a GPU resource",
                        kind.name()
                    ),
                    span,
                    "use a little-endian integer type and convert explicitly in the compute pass",
                );
                None
            }
            Ty::Int(kind) => Some((kind.size(), kind.size())),
            Ty::F32 => Some((4, 4)),
            Ty::F64 => Some((8, 8)),
            Ty::Array {
                length: Some(count),
                element,
            } => self.array_info(element, *count, span),
            Ty::Array { length: None, .. } => {
                self.issue(
                    "E0327",
                    "slices are not supported in GPU layouts".to_owned(),
                    span,
                    "use a fixed-length array in GPU structs",
                );
                None
            }
            Ty::Named(def) if self.is_struct(*def) => self.check_struct(*def, span, false),
            other => {
                self.issue(
                    "E0327",
                    format!(
                        "type `{}` is not supported in GPU layouts",
                        crate::ty::ty_display(other, self.resolution)
                    ),
                    span,
                    "use integers, floats, fixed arrays or #[repr(C)] structs",
                );
                None
            }
        }
    }

    pub(super) fn is_struct(&self, def: DefId) -> bool {
        self.resolution
            .def(def)
            .is_some_and(|item| item.kind() == DefKind::StructType)
    }

    pub(super) fn array_info(
        &mut self,
        element: &Ty,
        count: u64,
        span: ByteSpan,
    ) -> Option<(u64, u64)> {
        if count == 0 {
            self.issue(
                "E0327",
                "zero-length arrays are not supported in GPU layouts".to_owned(),
                span,
                "use a nonzero array length",
            );
            return None;
        }
        let (size, align) = self.type_info(element, span)?;
        if align == 0 || !size.is_multiple_of(align) {
            self.issue(
                "E0327",
                "GPU array element stride is not a multiple of its alignment".to_owned(),
                span,
                "use a naturally aligned element type",
            );
            return None;
        }
        Some((size.checked_mul(count)?, align))
    }
}

pub(super) fn align_up(value: u64, align: u64) -> Option<u64> {
    let align = align.max(1);
    let remainder = value % align;
    if remainder == 0 {
        Some(value)
    } else {
        value.checked_add(align - remainder)
    }
}
