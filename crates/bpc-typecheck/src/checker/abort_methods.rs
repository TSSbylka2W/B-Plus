use super::Checker;
use crate::ty::Ty;
use bpc_parser::ast::{Expr, ExprKind};
use bpc_resolver::DefKind;

const ABORT_METHODS: &[&str] = &["unwrap", "expect", "panic", "unwrap_unchecked"];

impl Checker<'_> {
    pub(crate) fn try_infer_abort_method(&mut self, callee: &Expr, args: &[Expr]) -> Option<Ty> {
        let ExprKind::Member { object, name } = &callee.kind else {
            return None;
        };
        if !ABORT_METHODS.contains(&name.as_str()) {
            return None;
        }
        let object_ty = self.check_expr(object, None);
        let Ty::Named(def_id) = object_ty else {
            return None;
        };
        if !self
            .resolution
            .def(def_id)
            .is_some_and(|def| def.kind() == DefKind::EnumType)
        {
            return None;
        }
        for arg in args {
            self.check_expr(arg, None);
        }
        let payload = self
            .enum_variants
            .get(&def_id)
            .and_then(|variants| {
                variants
                    .iter()
                    .find_map(|(_, fields)| fields.first().cloned())
            })
            .unwrap_or(Ty::Any);
        self.types.insert(callee.span, object_ty);
        Some(payload)
    }
}
