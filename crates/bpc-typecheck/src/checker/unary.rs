use super::Checker;
use crate::ty::Ty;
use bpc_parser::ast::{Expr, UnaryOp};

impl Checker<'_> {
    pub(super) fn infer_unary(&mut self, op: UnaryOp, operand: &Expr, expected: Option<&Ty>) -> Ty {
        match op {
            UnaryOp::Negate => {
                let numeric_expected = match expected {
                    Some(ty) if ty.is_numeric() => Some(ty),
                    _ => None,
                };
                let ty = self.check_expr(operand, numeric_expected);
                if !ty.is_numeric() && !matches!(ty, Ty::Any) {
                    let name = self.ty_name(&ty);
                    self.error(
                        "E0303",
                        format!("cannot negate value of type `{name}`"),
                        operand.span,
                        "negation requires a numeric operand",
                    );
                    return Ty::Any;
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
                if !ty.is_integer() && !matches!(ty, Ty::Any) {
                    let name = self.ty_name(&ty);
                    self.error(
                        "E0303",
                        format!("cannot apply bitwise not to type `{name}`"),
                        operand.span,
                        "bitwise not requires an integer operand",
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
                    Ty::Ref(inner) | Ty::MutRef(inner) => *inner,
                    Ty::Any => Ty::Any,
                    other => {
                        let name = self.ty_name(&other);
                        self.error(
                            "E0303",
                            format!("cannot dereference value of type `{name}`"),
                            operand.span,
                            "dereference requires a reference",
                        );
                        Ty::Any
                    }
                }
            }
        }
    }
}
