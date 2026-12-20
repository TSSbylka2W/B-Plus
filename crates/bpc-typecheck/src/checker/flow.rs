use super::Checker;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{AssignOp, Expr, ExprKind, TypeExpr, UnaryOp};

impl Checker<'_> {
    pub(crate) fn infer_assign(&mut self, target: &Expr, op: AssignOp, value: &Expr) -> Ty {
        let target_ty = self.check_assign_target(target);
        self.check_assign_borrow(target);
        if op == AssignOp::Assign {
            self.check_expr_with(
                value,
                Some(&target_ty),
                "E0301",
                "assign a value matching the target type",
            );
            if let ExprKind::Identifier(name) = &target.kind {
                let origins = self.expr_origins(value.span);
                self.update_binding_origins(name, origins);
            }
            return Ty::Void;
        }
        self.check_expr_with(
            value,
            Some(&target_ty),
            "E0302",
            "compound assignment requires matching operand types",
        );
        let valid = match op {
            AssignOp::Assign => true,
            AssignOp::AddAssign
            | AssignOp::SubtractAssign
            | AssignOp::MultiplyAssign
            | AssignOp::DivideAssign => target_ty.is_numeric(),
            AssignOp::RemainderAssign
            | AssignOp::BitAndAssign
            | AssignOp::BitOrAssign
            | AssignOp::BitXorAssign
            | AssignOp::ShiftLeftAssign
            | AssignOp::ShiftRightAssign => target_ty.is_integer(),
        };
        if !valid && !matches!(target_ty, Ty::Any) {
            let name = self.ty_name(&target_ty);
            self.error(
                "E0302",
                format!("compound assignment is not supported for type `{name}`"),
                target.span,
                "use a numeric or integer target for compound assignment",
            );
        }
        Ty::Void
    }

    fn check_assign_target(&mut self, target: &Expr) -> Ty {
        self.check_mutable_root(target);
        self.check_expr(target, None)
    }

    fn check_mutable_root(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Identifier(name) => {
                if let Some(binding) = self.lookup(name)
                    && !binding.mutable
                {
                    let fix = binding.mutable_fix_at.and_then(super::make_mutable_fix);
                    self.error_with_fix(
                        "E0315",
                        format!("cannot assign to immutable binding `{name}`"),
                        expr.span,
                        "declare the binding with `var` or `let mut`",
                        fix,
                    );
                }
            }
            ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => {
                let object_ty = self.check_place_object(object);
                match object_ty {
                    Ty::Ref(_) => self.error(
                        "E0315",
                        "cannot assign through an immutable reference".to_owned(),
                        expr.span,
                        "use a mutable reference for assignment",
                    ),
                    Ty::MutRef(_) | Ty::Ptr(_) => {}
                    _ => self.check_mutable_root(object),
                }
            }
            ExprKind::Paren(inner) => self.check_mutable_root(inner),
            ExprKind::Unary {
                op: UnaryOp::Dereference,
                operand,
            } => {
                let operand_ty = self.check_expr(operand, None);
                if matches!(operand_ty, Ty::Ref(_)) {
                    self.error(
                        "E0315",
                        "cannot assign through an immutable reference".to_owned(),
                        expr.span,
                        "use a mutable reference for assignment",
                    );
                }
            }
            _ => {
                self.error(
                    "E0315",
                    "expression is not a valid assignment target".to_owned(),
                    expr.span,
                    "assign to a variable, field or array element",
                );
            }
        }
    }

    pub(crate) fn infer_return(&mut self, value: Option<&Expr>, span: ByteSpan) -> Ty {
        let return_ty = self.return_ty.clone();
        if let Some(value) = value {
            self.check_expr_with(
                value,
                Some(&return_ty),
                "E0307",
                "return a value matching the function return type",
            );
            self.check_return_origins(Some(value));
        } else if !matches!(return_ty, Ty::Void | Ty::Any) {
            let name = self.ty_name(&return_ty);
            self.error(
                "E0307",
                format!("function must return a value of type `{name}`"),
                span,
                "return a value of the declared type",
            );
        }
        Ty::Never
    }

    pub(crate) fn infer_cast(&mut self, operand: &Expr, target: &TypeExpr) -> Ty {
        let operand_ty = self.check_expr(operand, None);
        let target_ty = self.resolve_type(target);
        let valid = (castable(&operand_ty) && castable(&target_ty))
            || reinterpretable(&operand_ty, &target_ty);
        if !valid {
            let from = self.ty_name(&operand_ty);
            let to = self.ty_name(&target_ty);
            self.error(
                "E0303",
                format!("cannot cast value of type `{from}` to `{to}`"),
                operand.span,
                "cast between scalar, reference and pointer types",
            );
        }
        if matches!(&target_ty, Ty::Ptr(inner) if self.is_view_type(inner)) {
            self.register_view_cast(operand.span, operand);
        }
        target_ty
    }
}

fn castable(ty: &Ty) -> bool {
    ty.is_scalar()
        || matches!(
            ty,
            Ty::Any | Ty::String | Ty::Ptr(_) | Ty::Null | Ty::Ref(_) | Ty::MutRef(_)
        )
}

fn reinterpretable(source: &Ty, target: &Ty) -> bool {
    let aggregate_pair = matches!(source, Ty::Vector { .. } | Ty::Array { .. })
        && matches!(target, Ty::Vector { .. } | Ty::Array { .. });
    aggregate_pair && source.fixed_bytes().is_some() && source.fixed_bytes() == target.fixed_bytes()
}
