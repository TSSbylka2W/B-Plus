use super::Checker;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{BinaryOp, Expr, UnaryOp};

impl Checker<'_> {
    pub(crate) fn infer_binary(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        expected: Option<&Ty>,
    ) -> Ty {
        let span = left.span.merge(right.span);
        match op {
            BinaryOp::LogicalAnd | BinaryOp::LogicalOr => {
                let bool_ty = Ty::Bool;
                self.check_expr_with(
                    left,
                    Some(&bool_ty),
                    "E0313",
                    "logical operators require boolean operands",
                );
                self.check_expr_with(
                    right,
                    Some(&bool_ty),
                    "E0313",
                    "logical operators require boolean operands",
                );
                Ty::Bool
            }
            BinaryOp::Equal | BinaryOp::NotEqual => {
                let left_ty = self.check_expr(left, None);
                self.check_expr_with(
                    right,
                    Some(&left_ty),
                    "E0302",
                    "compare values of the same type",
                );
                Ty::Bool
            }
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual => {
                let left_ty = self.check_expr(left, None);
                let right_ty = self.check_expr_with(
                    right,
                    Some(&left_ty),
                    "E0302",
                    "ordering requires operands of the same type",
                );
                if !left_ty.is_numeric() && !matches!(left_ty, Ty::String | Ty::Any) {
                    self.binary_error(op, &left_ty, &right_ty, span);
                }
                Ty::Bool
            }
            BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Remainder => {
                let numeric_expected = match expected {
                    Some(ty) if ty.is_numeric() => Some(ty),
                    _ => None,
                };
                let left_ty = self.check_expr(left, numeric_expected);
                let right_ty = self.check_expr_with(
                    right,
                    Some(&left_ty),
                    "E0302",
                    "both operands must have the same type",
                );
                if !left_ty.is_numeric() && !matches!(left_ty, Ty::Any) {
                    self.binary_error(op, &left_ty, &right_ty, span);
                }
                if op == BinaryOp::Remainder && left_ty.is_float() {
                    let name = self.ty_name(&left_ty);
                    self.error(
                        "E0302",
                        format!("operator `%` requires integer operands, found `{name}`"),
                        span,
                        "cast the floating-point values to an integer first",
                    );
                    return Ty::Any;
                }
                left_ty
            }
            BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => {
                let integer_expected = match expected {
                    Some(ty) if ty.is_integer() => Some(ty),
                    _ => None,
                };
                let left_ty = self.check_expr(left, integer_expected);
                let right_ty = self.check_expr_with(
                    right,
                    Some(&left_ty),
                    "E0302",
                    "bitwise operators require integers of the same type",
                );
                if !left_ty.is_integer() && !matches!(left_ty, Ty::Any) {
                    self.binary_error(op, &left_ty, &right_ty, span);
                }
                left_ty
            }
            BinaryOp::ShiftLeft | BinaryOp::ShiftRight => {
                let left_ty = self.check_expr(left, None);
                let right_ty = self.check_expr(right, None);
                if (!left_ty.is_integer() && !matches!(left_ty, Ty::Any))
                    || (!right_ty.is_integer() && !matches!(right_ty, Ty::Any))
                {
                    self.binary_error(op, &left_ty, &right_ty, span);
                }
                left_ty
            }
        }
    }

    fn binary_error(&mut self, op: BinaryOp, left: &Ty, right: &Ty, span: ByteSpan) {
        let symbol = Self::binary_op_symbol(op);
        let left_name = self.ty_name(left);
        let right_name = self.ty_name(right);
        let message =
            format!("operator `{symbol}` cannot be applied to `{left_name}` and `{right_name}`");
        self.error(
            "E0302",
            message,
            span,
            "use matching numeric types or an explicit cast",
        );
    }

    pub(crate) fn infer_unary(&mut self, op: UnaryOp, operand: &Expr, expected: Option<&Ty>) -> Ty {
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

    pub(crate) fn infer_call(&mut self, callee: &Expr, args: &[Expr]) -> Ty {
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
