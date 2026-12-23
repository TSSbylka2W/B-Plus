use super::Rules;
use super::domain::{InitState, Interval, State};
use super::expr::Value;
use super::float_domain::FloatInterval;
use bpc_parser::ast::{BinaryOp, Expr};
use bpc_typecheck::Ty;

impl Rules<'_> {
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
        let float_interval = ty.is_float().then(|| FloatInterval::from_type(&ty));
        let shape = if matches!(ty, Ty::Array { .. } | Ty::Named(_)) {
            Some(InitState::All)
        } else {
            None
        };
        Value {
            interval,
            float_interval,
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
