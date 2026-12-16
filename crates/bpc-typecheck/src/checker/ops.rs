use super::Checker;
use crate::const_eval::{eval_int, fits_int};
use crate::ty::{IntKind, Ty};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{BinaryOp, Expr};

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
                if !left_ty.is_numeric()
                    && !matches!(left_ty, Ty::String | Ty::Any | Ty::Ptr(_) | Ty::Null)
                {
                    self.binary_error(op, &left_ty, &right_ty, span);
                }
                Ty::Bool
            }
            BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Remainder => self.infer_arith(op, left, right, expected, span),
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
                let integer_expected = match expected {
                    Some(ty) if ty.is_integer() => Some(ty),
                    _ => None,
                };
                let left_ty = self.check_expr(left, integer_expected);
                let right_ty = self.check_expr(right, None);
                if (!left_ty.is_integer() && !matches!(left_ty, Ty::Any))
                    || (!right_ty.is_integer() && !matches!(right_ty, Ty::Any))
                {
                    self.binary_error(op, &left_ty, &right_ty, span);
                }
                if let Ty::Int(kind) = &left_ty
                    && let Some(amount) = eval_int(right)
                    && (amount < 0 || amount >= i128::from(kind.bits()))
                {
                    self.error(
                        "E0332",
                        format!(
                            "shift amount {amount} is out of range for `{}`",
                            kind.name()
                        ),
                        span,
                        "use a shift amount between 0 and the bit width minus one",
                    );
                }
                left_ty
            }
        }
    }

    fn infer_arith(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        expected: Option<&Ty>,
        span: ByteSpan,
    ) -> Ty {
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
        let divisor_zero = matches!(op, BinaryOp::Divide | BinaryOp::Remainder)
            && left_ty.is_integer()
            && eval_int(right) == Some(0);
        if divisor_zero {
            let symbol = if op == BinaryOp::Divide { "/" } else { "%" };
            self.error(
                "E0329",
                format!("constant division by zero in `{symbol}`"),
                span,
                "the divisor is zero at compile time",
            );
        }
        if !divisor_zero
            && let Ty::Int(kind) = &left_ty
            && let (Some(left_value), Some(right_value)) = (eval_int(left), eval_int(right))
        {
            self.check_const_arith(op, left_value, right_value, *kind, span);
        }
        left_ty
    }

    fn check_const_arith(
        &mut self,
        op: BinaryOp,
        left: i128,
        right: i128,
        kind: IntKind,
        span: ByteSpan,
    ) {
        let result = match op {
            BinaryOp::Add => left.checked_add(right),
            BinaryOp::Subtract => left.checked_sub(right),
            BinaryOp::Multiply => left.checked_mul(right),
            BinaryOp::Divide => left.checked_div(right),
            BinaryOp::Remainder => left.checked_rem(right),
            _ => return,
        };
        if result.is_none_or(|value| !fits_int(kind, value)) {
            self.error(
                "E0331",
                format!("constant expression overflows `{}`", kind.name()),
                span,
                "use a wider integer type or an explicit cast",
            );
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
