use super::Rules;
use super::domain::{
    Interval, State, add_interval, clamp_interval, div_interval, fits_interval, mul_interval,
    rem_interval, sub_interval,
};
use super::expr::Value;
use bpc_parser::ast::{BinaryOp, Expr};
use bpc_typecheck::Ty;

impl Rules<'_> {
    pub(super) fn eval_binary(
        &mut self,
        expr: &Expr,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        state: &mut State,
        overflow: bool,
    ) -> Value {
        if matches!(
            op,
            BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
        ) {
            return self.eval_compare_value(expr, op, left, right, state);
        }
        if matches!(op, BinaryOp::LogicalAnd | BinaryOp::LogicalOr) {
            return self.eval_logical_value(expr, op, left, right, state);
        }
        let left_value = self.eval_expr(left, state, overflow);
        let right_value = self.eval_expr(right, state, overflow);
        self.consume_value(&left_value, state, left.span);
        self.consume_value(&right_value, state, right.span);
        let secret = left_value.secret || right_value.secret;
        let tainted = left_value.tainted || right_value.tainted;
        let ty = self.expr_ty(expr);
        if ty.is_float() {
            let left_ty = self.expr_ty(left);
            let right_ty = self.expr_ty(right);
            let left_f = Self::float_of(&left_value, &left_ty);
            let right_f = Self::float_of(&right_value, &right_ty);
            let result = self.float_binary_result(expr.span, op, &left_f, &right_f);
            return Value {
                float_interval: Some(result),
                secret,
                tainted,
                ..Value::default()
            };
        }
        let left_interval = left_value.interval.clone();
        let right_interval = right_value.interval.clone();
        if matches!(op, BinaryOp::Divide | BinaryOp::Remainder) {
            if right_value.secret {
                self.report_secret_use(right.span, "division");
            }
            if matches!(ty, Ty::Int(_)) {
                let excluded_zero = self.var_def_peeled(right).is_some_and(|id| {
                    state
                        .excluded
                        .get(&id)
                        .is_some_and(|values| values.contains(&0))
                });
                let may_zero = right_interval
                    .as_ref()
                    .is_none_or(|interval| interval.contains_zero() && !excluded_zero);
                if may_zero {
                    let symbol = if op == BinaryOp::Divide { "/" } else { "%" };
                    if self.total {
                        self.report(
                            "E0449",
                            format!("divisor of `{symbol}` may be zero in a total function"),
                            expr.span,
                            "use a static range that excludes zero or guard the divisor before dividing",
                        );
                    } else {
                        self.report(
                            "E0412",
                            format!("divisor of `{symbol}` may be zero"),
                            expr.span,
                            "guard the divisor so it is provably non-zero before dividing",
                        );
                    }
                    return Value::default();
                }
            }
        }
        let mut result = match (left_interval, right_interval) {
            (Some(left), Some(right)) => match op {
                BinaryOp::Add => add_interval(&left, &right),
                BinaryOp::Subtract => sub_interval(&left, &right),
                BinaryOp::Multiply => mul_interval(&left, &right),
                BinaryOp::Divide => div_interval(&left, &right),
                BinaryOp::Remainder => rem_interval(&left, &right),
                BinaryOp::BitAnd
                | BinaryOp::BitOr
                | BinaryOp::BitXor
                | BinaryOp::ShiftLeft
                | BinaryOp::ShiftRight => super::bit_interval::eval_bitwise(op, &left, &right),
                _ => None,
            },
            _ => None,
        };
        if op == BinaryOp::Subtract {
            self.tighten_subtraction_expr(left, right, state, &mut result);
        }
        self.check_binary_overflow(expr, op, &ty, result.as_ref(), overflow);
        let interval = result.map(|res| clamp_interval(res, &ty));
        Value {
            interval,
            secret,
            tainted,
            ..Value::default()
        }
    }

    fn check_binary_overflow(
        &mut self,
        expr: &Expr,
        op: BinaryOp,
        ty: &Ty,
        result: Option<&Interval>,
        overflow: bool,
    ) {
        let arithmetic = !ty.is_vector()
            && !matches!(ty, Ty::String)
            && (matches!(op, BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply)
                || (self.total && matches!(op, BinaryOp::Divide | BinaryOp::Remainder)));
        if !((overflow || self.total) && !self.generic && arithmetic) {
            return;
        }
        let safe = result.is_some_and(|res| matches!(ty, Ty::Any) || fits_interval(res, ty));
        if !safe && self.total {
            self.report(
                "E0446",
                "arithmetic in a total function may overflow".to_owned(),
                expr.span,
                "narrow operands with static ranges so the result fits the integer type",
            );
        } else if !safe {
            self.report(
                "E0412",
                "index or size arithmetic may overflow".to_owned(),
                expr.span,
                "use a narrower expression or prove the result fits in the integer type",
            );
        }
    }
}
