use super::{Binding, ByteSpan, Expr, ExprKind, HirExpr, HirExprKind, Lowerer, Ty, UnaryOp};
impl Lowerer<'_> {
    pub(crate) fn lower_identifier(&self, name: &str, span: ByteSpan) -> HirExprKind {
        if let Some(binding) = self.lookup_binding(name) {
            return match binding {
                Binding::Local(id) => HirExprKind::Local(id),
                Binding::Global(id) => HirExprKind::Global(id),
            };
        }
        if let Some(def) = self.references.get(&span).copied() {
            if let Some(id) = self.function_ids.get(&def).copied() {
                return HirExprKind::Function(id);
            }
            if let Some(id) = self.global_ids.get(&def).copied() {
                return HirExprKind::Global(id);
            }
            return HirExprKind::Opaque {
                name: name.to_owned(),
                def: Some(def),
            };
        }
        if let Some(def) = self.resolution.lookup_from_root(name) {
            if let Some(id) = self.function_ids.get(&def).copied() {
                return HirExprKind::Function(id);
            }
            if let Some(id) = self.global_ids.get(&def).copied() {
                return HirExprKind::Global(id);
            }
            return HirExprKind::Opaque {
                name: name.to_owned(),
                def: Some(def),
            };
        }
        HirExprKind::Opaque {
            name: name.to_owned(),
            def: None,
        }
    }

    pub(crate) fn lower_member(
        &mut self,
        object: &Expr,
        name: &str,
        span: ByteSpan,
    ) -> HirExprKind {
        if let ExprKind::Identifier(base) = &object.kind
            && let Some(def) = self.resolution.lookup_from_root(base)
            && let Some(enum_id) = self.enum_ids.get(&def).copied()
        {
            let variant = self.enum_variant_index(enum_id, name).unwrap_or_else(|| {
                self.error(
                    "E0504",
                    format!("enum variant `{name}` was not found"),
                    span,
                    "use a variant declared in the enum",
                );
                0
            });
            return HirExprKind::EnumVariant { enum_id, variant };
        }
        let (object_ty, lowered) = self.auto_deref(object);
        let lowered = Box::new(lowered);
        let index = self.field_index(&object_ty, name);
        if matches!(object_ty, Ty::Named(_)) && index.is_none() {
            self.error(
                "E0503",
                format!("field `{name}` was not found on the struct"),
                span,
                "use a field declared in the struct",
            );
        }
        HirExprKind::Field {
            object: lowered,
            name: name.to_owned(),
            index,
        }
    }

    fn auto_deref(&mut self, object: &Expr) -> (Ty, HirExpr) {
        self.auto_deref_mode(object, true)
    }

    pub(crate) fn auto_deref_refs(&mut self, object: &Expr) -> (Ty, HirExpr) {
        self.auto_deref_mode(object, false)
    }

    fn auto_deref_mode(&mut self, object: &Expr, peel_ptr: bool) -> (Ty, HirExpr) {
        let mut ty = self.ty_of_expr(object);
        let mut lowered = self.lower_expr(object);
        loop {
            let inner_ty = match ty {
                Ty::Ref(inner) | Ty::MutRef(inner) => *inner,
                Ty::Ptr(inner) if peel_ptr => *inner,
                other => return (other, lowered),
            };
            lowered = HirExpr::new(
                HirExprKind::Unary {
                    op: UnaryOp::Dereference,
                    operand: Box::new(lowered),
                },
                inner_ty.clone(),
                object.span,
            );
            ty = inner_ty;
        }
    }

    fn field_index(&self, object_ty: &Ty, name: &str) -> Option<u32> {
        let Ty::Named(def) = object_ty else {
            return None;
        };
        let struct_id = self.struct_ids.get(def).copied()?;
        let fields = &self.structs.get(struct_id.index())?.fields;
        let position = fields.iter().position(|field| field.name == name)?;
        u32::try_from(position).ok()
    }
}
