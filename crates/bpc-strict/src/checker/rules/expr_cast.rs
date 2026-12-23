use super::Rules;
use super::domain::{InitState, Interval, State, clamp_interval, fits_interval};
use super::expr::{ResourceRef, Value};
use super::float_domain::FloatInterval;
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
        let mut result = self.cast_typed(value, &operand_ty, &target_ty, operand.span);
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

    fn cast_typed(
        &mut self,
        value: Value,
        source_ty: &Ty,
        target: &Ty,
        span: bpc_diagnostics::ByteSpan,
    ) -> Value {
        if source_ty.is_float() {
            let source = Self::float_of(&value, source_ty);
            if target.is_float() {
                let (_, float_interval) =
                    self.float_cast(span, &source, target, "floating-point cast");
                return Value {
                    interval: None,
                    float_interval,
                    ..value
                };
            }
            if matches!(target, Ty::Int(_)) {
                let (interval, float_interval) =
                    self.float_cast(span, &source, target, "float-to-integer cast");
                return Value {
                    interval,
                    float_interval,
                    ..value
                };
            }
            return Value {
                interval: None,
                float_interval: None,
                ..value
            };
        }
        if target.is_float() {
            let float_interval = if matches!(source_ty, Ty::Int(_)) {
                let source = value
                    .interval
                    .clone()
                    .unwrap_or_else(|| Interval::from_type(source_ty));
                let converted = FloatInterval::from_int_interval(&source).narrow_for_type(target);
                self.check_float_value(span, &converted, "integer-to-float cast");
                converted
            } else {
                FloatInterval::unknown()
            };
            return Value {
                interval: None,
                float_interval: Some(float_interval),
                ..value
            };
        }
        Self::cast_value(value, target)
    }

    fn cast_value(value: Value, target: &Ty) -> Value {
        let interval = value.interval.map(|interval| {
            if fits_interval(&interval, target) {
                clamp_interval(interval, target)
            } else {
                Interval::from_type(target)
            }
        });
        Value {
            interval,
            float_interval: None,
            ..value
        }
    }
}
