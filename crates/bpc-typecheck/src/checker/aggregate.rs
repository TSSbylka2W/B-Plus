use super::Checker;
use crate::const_eval::eval_int;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, ExprKind, FieldInit};
use bpc_resolver::{DefId, DefKind};
use std::collections::BTreeSet;

impl Checker<'_> {
    pub(crate) fn infer_member(&mut self, object: &Expr, name: &str, span: ByteSpan) -> Ty {
        if let ExprKind::Identifier(base) = &object.kind
            && let Some(def_id) = self.resolution.lookup_from_root(base)
            && self
                .resolution
                .def(def_id)
                .is_some_and(|def| def.kind() == DefKind::EnumType)
        {
            let enum_ty = Ty::Named(def_id);
            self.types.insert(object.span, enum_ty.clone());
            if self
                .enum_variant_fields(def_id, name)
                .is_some_and(|fields| !fields.is_empty())
            {
                self.error(
                    "E0305",
                    format!("variant `{name}` needs payload arguments"),
                    span,
                    "construct this variant with `(value)` arguments",
                );
            }
            return enum_ty;
        }
        let object_ty = peel_refs(self.check_expr(object, None));
        if let Ty::Named(def_id) = &object_ty {
            let field = self
                .struct_fields
                .get(def_id)
                .and_then(|fields| fields.get(name))
                .cloned();
            if let Some(field_ty) = field {
                return field_ty;
            }
            let type_name = self.ty_name(&object_ty);
            self.error(
                "E0310",
                format!("type `{type_name}` has no field `{name}`"),
                span,
                "use a field declared in the struct",
            );
            return Ty::Any;
        }
        if matches!(object_ty, Ty::Any) {
            return Ty::Any;
        }
        let type_name = self.ty_name(&object_ty);
        self.error(
            "E0310",
            format!("type `{type_name}` has no fields"),
            span,
            "field access requires a struct value",
        );
        Ty::Any
    }

    pub(crate) fn enum_variant_fields(&self, def: DefId, name: &str) -> Option<Vec<Ty>> {
        self.enum_variants
            .get(&def)?
            .iter()
            .find(|(variant, _)| variant == name)
            .map(|(_, fields)| fields.clone())
    }

    pub(crate) fn infer_index(&mut self, object: &Expr, index: &Expr, span: ByteSpan) -> Ty {
        let object_ty = peel_refs_only(self.check_expr(object, None));
        let saved = std::mem::replace(&mut self.skip_place_checks, 0);
        let index_ty = self.check_expr(index, None);
        self.skip_place_checks = saved;
        match object_ty {
            Ty::Array { length, element } => {
                self.check_index_kind(&index_ty, index, "array");
                self.check_const_index(index, length);
                *element
            }
            Ty::Ptr(element) => {
                self.check_index_kind(&index_ty, index, "pointer");
                *element
            }
            Ty::Any => Ty::Any,
            other => {
                let name = self.ty_name(&other);
                self.error(
                    "E0308",
                    format!("value of type `{name}` cannot be indexed"),
                    span,
                    "index into an array value",
                );
                Ty::Any
            }
        }
    }

    pub(crate) fn infer_array(&mut self, elements: &[Expr], expected: Option<&Ty>) -> Ty {
        let actual_len = u64::try_from(elements.len()).unwrap_or(u64::MAX);
        let expected_element = match expected {
            Some(Ty::Array { element, .. }) => Some((**element).clone()),
            _ => None,
        };
        let element_ty = if let Some(expected_ty) = expected_element {
            for element in elements {
                self.check_expr(element, Some(&expected_ty));
            }
            expected_ty
        } else if let Some(first) = elements.first() {
            let first_ty = self.check_expr(first, None);
            for element in &elements[1..] {
                self.check_expr_with(
                    element,
                    Some(&first_ty),
                    "E0301",
                    "all array elements must have the same type",
                );
            }
            first_ty
        } else {
            Ty::Any
        };
        Ty::Array {
            length: Some(actual_len),
            element: Box::new(element_ty),
        }
    }

    pub(crate) fn infer_array_repeat(
        &mut self,
        element: &Expr,
        count: u64,
        expected: Option<&Ty>,
    ) -> Ty {
        let expected_element = match expected {
            Some(Ty::Array { element, .. }) => Some((**element).clone()),
            _ => None,
        };
        let element_ty = if let Some(expected_ty) = expected_element {
            self.check_expr(element, Some(&expected_ty));
            expected_ty
        } else {
            self.check_expr(element, None)
        };
        Ty::Array {
            length: Some(count),
            element: Box::new(element_ty),
        }
    }

    pub(crate) fn infer_struct_literal(&mut self, name: &str, fields: &[FieldInit]) -> Ty {
        let Some(def_id) = self.struct_def_id(name) else {
            for field in fields {
                self.check_expr(&field.value, None);
            }
            return Ty::Any;
        };
        let layout = self.struct_fields.get(&def_id).cloned().unwrap_or_default();
        let mut seen = BTreeSet::new();
        for field in fields {
            if !seen.insert(field.name.as_str()) {
                self.error(
                    "E0330",
                    format!("field `{}` is specified more than once", field.name),
                    field.value.span,
                    "remove the duplicate field initializer",
                );
            }
            if let Some(field_ty) = layout.get(&field.name) {
                self.check_expr(&field.value, Some(field_ty));
            } else {
                self.error(
                    "E0310",
                    format!("struct `{name}` has no field `{}`", field.name),
                    field.value.span,
                    "use a field declared in the struct",
                );
                self.check_expr(&field.value, None);
            }
        }
        Ty::Named(def_id)
    }

    fn check_index_kind(&mut self, index_ty: &Ty, index: &Expr, target: &str) {
        if !index_ty.is_integer() && !matches!(index_ty, Ty::Any) {
            let name = self.ty_name(index_ty);
            self.error(
                "E0309",
                format!("{target} index must be an integer, found `{name}`"),
                index.span,
                "use an integer expression as the index",
            );
        }
    }

    fn check_const_index(&mut self, index: &Expr, length: Option<u64>) {
        let Some(bound) = length else {
            return;
        };
        let Some(value) = eval_int(index) else {
            return;
        };
        let limit = i128::from(bound);
        if value < 0 || value >= limit {
            self.error(
                "E0328",
                format!("array index {value} is out of bounds for length {bound}"),
                index.span,
                "use an index in 0..length",
            );
        }
    }
}

fn peel_refs(mut ty: Ty) -> Ty {
    loop {
        let next = match ty {
            Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Ptr(inner) => *inner,
            other => return other,
        };
        ty = next;
    }
}

fn peel_refs_only(mut ty: Ty) -> Ty {
    loop {
        let next = match ty {
            Ty::Ref(inner) | Ty::MutRef(inner) => *inner,
            other => return other,
        };
        ty = next;
    }
}
