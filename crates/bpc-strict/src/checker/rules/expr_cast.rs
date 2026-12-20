use super::Rules;
use super::domain::{InitState, Interval, State, clamp_interval, fits_interval};
use super::expr::{ResourceRef, Value};
use super::index::resolve_type_expr;
use bpc_parser::ast::{Expr, TypeExpr};
use bpc_typecheck::Ty;

impl Rules<'_> {
    pub(super) fn eval_cast(
        &mut self,
        operand: &Expr,
        target: &TypeExpr,
        state: &mut State,
        overflow: bool,
    ) -> Value {
        let operand_ty = self.expr_ty(operand);
        let value = self.eval_expr(operand, state, overflow);
        let target_ty = resolve_type_expr(target, self.resolution);
        let escaping = matches!(target_ty, Ty::Ptr(_) | Ty::String);
        let secret = value.secret
            || (matches!(target_ty, Ty::String) && self.secret_buffer_arg(operand, state));
        let source_shape = value.shape.clone();
        self.consume_value_allowing_resource(&value, state, operand.span, escaping);
        let resource = value.resource.clone();
        let mut result = Self::cast_value(value, &target_ty);
        result.secret = secret;
        if matches!(target_ty, Ty::Vector { .. }) {
            if matches!(operand_ty, Ty::Array { .. }) && source_shape != Some(InitState::All) {
                self.report(
                    "E0414",
                    "vector cast may read array elements before they are initialized".to_owned(),
                    operand.span,
                    "initialize every element before casting the array to a vector",
                );
            }
            result.shape = Some(InitState::All);
        } else if matches!(target_ty, Ty::Array { .. }) && matches!(operand_ty, Ty::Vector { .. }) {
            result.shape = Some(InitState::All);
        }
        if escaping {
            if let Some(ResourceRef::Owned(source)) = resource {
                self.resource_transfer(source, state);
            }
            result.resource = None;
        }
        result
    }

    fn cast_value(value: Value, target: &Ty) -> Value {
        let interval = value.interval.map(|interval| {
            if fits_interval(&interval, target) {
                clamp_interval(interval, target)
            } else {
                Interval::from_type(target)
            }
        });
        Value { interval, ..value }
    }
}
