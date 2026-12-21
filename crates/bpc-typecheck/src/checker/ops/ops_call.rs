use super::super::Checker;
use crate::ty::Ty;
use bpc_parser::ast::{Expr, ExprKind};
use bpc_resolver::DefKind;

impl Checker<'_> {
    pub(crate) fn infer_call(&mut self, callee: &Expr, args: &[Expr]) -> Ty {
        if let Some(ty) = self.try_infer_scan_method(callee, args) {
            return ty;
        }
        if let Some(ty) = self.try_infer_abort_method(callee, args) {
            return ty;
        }
        if let Some(ty) = self.try_infer_enum_variant(callee, args) {
            return ty;
        }
        let callee_ty = self.check_expr(callee, None);
        match callee_ty {
            Ty::Fn { params, ret } => {
                if args.len() != params.len() {
                    let expected = params.len();
                    let found = args.len();
                    self.error(
                        "E0305",
                        format!("function expects {expected} argument(s), found {found}"),
                        callee.span,
                        "pass the exact number of arguments declared by the function",
                    );
                }
                if self.is_len_builtin(callee) {
                    for arg in args {
                        let arg_ty = self.check_expr(arg, None);
                        let valid = matches!(arg_ty, Ty::Array { .. } | Ty::Any);
                        if !valid {
                            let name = self.ty_name(&arg_ty);
                            self.error(
                                "E0306",
                                format!("`len` expects an array or slice, found `{name}`"),
                                arg.span,
                                "pass an array or a slice to `len`",
                            );
                        }
                    }
                    return *ret;
                }
                for (index, arg) in args.iter().enumerate() {
                    if let Some(param) = params.get(index) {
                        self.check_expr_with(
                            arg,
                            Some(param),
                            "E0306",
                            "argument type must match the parameter type",
                        );
                    } else {
                        self.check_expr(arg, None);
                    }
                }
                *ret
            }
            Ty::Any => {
                for arg in args {
                    self.check_expr(arg, None);
                }
                Ty::Any
            }
            other => {
                let name = self.ty_name(&other);
                self.error(
                    "E0304",
                    format!("value of type `{name}` is not callable"),
                    callee.span,
                    "call a function or a function value",
                );
                for arg in args {
                    self.check_expr(arg, None);
                }
                Ty::Any
            }
        }
    }

    fn try_infer_enum_variant(&mut self, callee: &Expr, args: &[Expr]) -> Option<Ty> {
        let ExprKind::Member { object, name } = &callee.kind else {
            return None;
        };
        let ExprKind::Identifier(base) = &object.kind else {
            return None;
        };
        let def_id = self.resolution.lookup_from_root(base)?;
        if !self
            .resolution
            .def(def_id)
            .is_some_and(|def| def.kind() == DefKind::EnumType)
        {
            return None;
        }
        let enum_ty = Ty::Named(def_id);
        self.types.insert(object.span, enum_ty.clone());
        self.types.insert(callee.span, enum_ty.clone());
        if let Some(fields) = self.enum_variant_fields(def_id, name) {
            if args.len() != fields.len() {
                self.error(
                    "E0305",
                    format!(
                        "variant `{name}` expects {} argument(s), found {}",
                        fields.len(),
                        args.len()
                    ),
                    callee.span,
                    "pass the exact number of payload values declared by the variant",
                );
            }
            for (index, arg) in args.iter().enumerate() {
                if let Some(field_ty) = fields.get(index) {
                    self.check_expr_with(
                        arg,
                        Some(field_ty),
                        "E0306",
                        "payload type must match the variant field type",
                    );
                } else {
                    self.check_expr(arg, None);
                }
            }
        } else {
            for arg in args {
                self.check_expr(arg, None);
            }
        }
        Some(enum_ty)
    }

    fn is_len_builtin(&self, callee: &Expr) -> bool {
        let bpc_parser::ast::ExprKind::Identifier(name) = &callee.kind else {
            return false;
        };
        if name != "len" {
            return false;
        }
        let Some(def) = self.resolution.lookup_from_root(name) else {
            return false;
        };
        self.resolution
            .def(def)
            .is_some_and(|def| def.kind() == bpc_resolver::DefKind::BuiltinFunction)
    }
}
