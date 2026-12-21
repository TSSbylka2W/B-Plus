use super::Rules;
use super::domain::{
    InitState, Interval, State, add_interval, clamp_interval, div_interval, fits_interval,
    mul_interval, rem_interval, sub_interval,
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
        let left_interval = left_value.interval.clone();
        let right_interval = right_value.interval.clone();
        let secret = left_value.secret || right_value.secret;
        let tainted = left_value.tainted || right_value.tainted;
        if matches!(op, BinaryOp::Divide | BinaryOp::Remainder) {
            if right_value.secret {
                self.report_secret_use(right.span, "division");
            }
            if matches!(self.expr_ty(expr), Ty::Int(_)) {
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
        let ty = self.expr_ty(expr);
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

    pub(super) fn eval_logical_value(
        &mut self,
        _expr: &Expr,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        state: &mut State,
    ) -> Value {
        let left_value = self.eval_expr(left, state, false);
        let left_truth = left_value.truth;
        if left_value.secret {
            self.report_secret_use(left.span, "short-circuit branching");
        }
        if op == BinaryOp::LogicalAnd && left_truth == Some(false) {
            return Value {
                truth: Some(false),
                secret: left_value.secret,
                tainted: left_value.tainted,
                ..Value::plain()
            };
        }
        if op == BinaryOp::LogicalOr && left_truth == Some(true) {
            return Value {
                truth: Some(true),
                secret: left_value.secret,
                tainted: left_value.tainted,
                ..Value::plain()
            };
        }
        let right_value = self.eval_expr(right, state, false);
        if right_value.secret {
            self.report_secret_use(right.span, "short-circuit branching");
        }
        let truth = match (left_truth, right_value.truth) {
            (Some(a), Some(b)) => Some(if op == BinaryOp::LogicalAnd {
                a && b
            } else {
                a || b
            }),
            _ => None,
        };
        Value {
            truth,
            secret: left_value.secret || right_value.secret,
            tainted: left_value.tainted || right_value.tainted,
            ..Value::plain()
        }
    }

    pub(super) fn eval_member(
        &mut self,
        expr: &Expr,
        object: &Expr,
        name: &str,
        state: &mut State,
        overflow: bool,
    ) -> Value {
        let object_value = self.eval_expr(object, state, overflow);
        self.consume_value(&object_value, state, object.span);
        self.check_member_read(object, name, expr.span, state);
        if let Some(root) = self.root_var_def(object) {
            self.check_alloc_var_access(
                root,
                super::domain::ThreadAccess::read(),
                state,
                expr.span,
            );
        }
        let ty = self.expr_ty(expr);
        let interval = matches!(ty, Ty::Int(_)).then(|| Interval::from_type(&ty));
        let shape = if matches!(ty, Ty::Array { .. } | Ty::Named(_)) {
            Some(InitState::All)
        } else {
            None
        };
        Value {
            interval,
            shape,
            secret: object_value.secret,
            tainted: object_value.tainted,
            ..Value::default()
        }
    }

    pub(super) fn eval_array(
        &mut self,
        expr: &Expr,
        elements: &[Expr],
        state: &mut State,
        overflow: bool,
    ) -> Value {
        let mut secret = false;
        let mut tainted = false;
        for element in elements {
            let value = self.eval_expr(element, state, overflow);
            self.consume_value(&value, state, element.span);
            secret |= value.secret;
            tainted |= value.tainted;
            if value.resource.is_some() {
                self.report(
                    "E0429",
                    "resources cannot be stored in array literals".to_owned(),
                    element.span,
                    "release the resource and store plain data instead",
                );
            }
        }
        let shape = match self.expr_ty(expr) {
            Ty::Array {
                length: Some(length),
                ..
            } if u64::try_from(elements.len()).ok() == Some(length) => InitState::All,
            _ => {
                let mut set = std::collections::BTreeSet::new();
                for index in 0..elements.len() {
                    if let Ok(value) = u64::try_from(index) {
                        set.insert(value);
                    }
                }
                InitState::Elements(set)
            }
        };
        Value {
            shape: Some(shape),
            secret,
            tainted,
            ..Value::default()
        }
    }

    pub(super) fn eval_array_repeat(
        &mut self,
        expr: &Expr,
        element: &Expr,
        count: u64,
        state: &mut State,
        overflow: bool,
    ) -> Value {
        let value = self.eval_expr(element, state, overflow);
        self.consume_value(&value, state, element.span);
        if value.resource.is_some() {
            self.report(
                "E0429",
                "resources cannot be repeated in array literals".to_owned(),
                element.span,
                "repeat only copyable values; create each resource separately",
            );
        }
        let shape = InitState::All;
        let _ = (expr, count);
        Value {
            shape: Some(shape),
            secret: value.secret,
            tainted: value.tainted,
            ..Value::default()
        }
    }

    pub(super) fn eval_struct_literal(
        &mut self,
        _expr: &Expr,
        _name: &str,
        fields: &[bpc_parser::ast::FieldInit],
        state: &mut State,
        overflow: bool,
    ) -> Value {
        let mut secret = false;
        let mut tainted = false;
        for field in fields {
            let value = self.eval_expr(&field.value, state, overflow);
            self.consume_value(&value, state, field.value.span);
            secret |= value.secret;
            tainted |= value.tainted;
            if value.resource.is_some() {
                self.report(
                    "E0429",
                    "resources cannot be stored in struct fields".to_owned(),
                    field.value.span,
                    "release the resource and store plain data instead",
                );
            }
        }
        Value {
            shape: Some(InitState::All),
            secret,
            tainted,
            ..Value::default()
        }
    }
}
