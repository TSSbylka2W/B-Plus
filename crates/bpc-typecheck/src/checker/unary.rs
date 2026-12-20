use super::Checker;
use super::borrow::type_may_hold_ref;
use crate::const_eval::{eval_int, fits_int};
use crate::ty::Ty;
use bpc_parser::ast::{Expr, ExprKind, Literal, UnaryOp};

impl Checker<'_> {
    pub(super) fn infer_unary_expr(
        &mut self,
        op: UnaryOp,
        operand: &Expr,
        expected: Option<&Ty>,
        span: bpc_diagnostics::ByteSpan,
    ) -> Ty {
        if matches!(op, UnaryOp::Reference | UnaryOp::MutableReference) {
            let ty = self.infer_unary(op, operand, expected);
            let paths = self.place_paths(operand);
            self.register_borrow_creation(op == UnaryOp::MutableReference, &paths, span);
            if type_may_hold_ref(&ty) {
                self.set_origins(span, paths);
            }
            return ty;
        }
        let ty = self.infer_unary(op, operand, expected);
        let view_access = matches!(
            self.types.get(&operand.span),
            Some(Ty::Ptr(inner)) if self.is_view_type(inner)
        );
        if op == UnaryOp::Dereference && type_may_hold_ref(&ty) && !view_access {
            let origins = self.expr_origins(operand.span);
            self.set_origins(span, origins);
        }
        ty
    }

    pub(super) fn infer_unary(&mut self, op: UnaryOp, operand: &Expr, expected: Option<&Ty>) -> Ty {
        match op {
            UnaryOp::Negate => {
                let numeric_expected = match expected {
                    Some(ty) if ty.is_numeric() || ty.is_float_vector() => Some(ty),
                    _ => None,
                };
                let ty = self.check_expr(operand, numeric_expected);
                if !ty.is_numeric() && !ty.is_float_vector() && !matches!(ty, Ty::Any) {
                    let name = self.ty_name(&ty);
                    self.error(
                        "E0303",
                        format!("cannot negate value of type `{name}`"),
                        operand.span,
                        "negation requires a numeric operand",
                    );
                    return Ty::Any;
                }
                let is_literal = matches!(operand.kind, ExprKind::Literal(Literal::Int(_)));
                if let Ty::Int(kind) = &ty
                    && !is_literal
                    && let Some(value) = eval_int(operand)
                    && fits_int(*kind, value)
                {
                    let negated = value.checked_neg();
                    if negated.is_none_or(|result| !fits_int(*kind, result)) {
                        self.error(
                            "E0331",
                            format!("constant expression overflows `{}`", kind.name()),
                            operand.span,
                            "use a wider integer type or an explicit cast",
                        );
                    }
                }
                ty
            }
            UnaryOp::Not => {
                let bool_ty = Ty::Bool;
                self.check_expr_with(
                    operand,
                    Some(&bool_ty),
                    "E0303",
                    "logical not requires a boolean operand",
                );
                Ty::Bool
            }
            UnaryOp::BitNot => {
                let ty = self.check_expr(operand, None);
                if !ty.is_integer() && !ty.is_integer_vector() && !matches!(ty, Ty::Any) {
                    let name = self.ty_name(&ty);
                    self.error(
                        "E0303",
                        format!("cannot apply bitwise not to type `{name}`"),
                        operand.span,
                        "bitwise not requires an integer or integer vector operand",
                    );
                    return Ty::Any;
                }
                ty
            }
            UnaryOp::Reference => {
                let inner = self.check_expr(operand, None);
                Ty::Ref(Box::new(inner))
            }
            UnaryOp::MutableReference => {
                let inner = self.check_expr(operand, None);
                Ty::MutRef(Box::new(inner))
            }
            UnaryOp::Dereference => {
                let ty = self.check_expr(operand, None);
                match ty {
                    Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Ptr(inner) => *inner,
                    Ty::Any | Ty::Null => Ty::Any,
                    other => {
                        let name = self.ty_name(&other);
                        self.error(
                            "E0303",
                            format!("cannot dereference value of type `{name}`"),
                            operand.span,
                            "dereference requires a reference or pointer",
                        );
                        Ty::Any
                    }
                }
            }
        }
    }
}
