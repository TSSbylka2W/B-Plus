use super::Rules;
use super::domain::{Interval, State};
use super::expr::Value;
use bpc_parser::ast::Expr;
use bpc_typecheck::Ty;

impl Rules<'_> {
    pub(super) fn eval_abort_method(
        &mut self,
        expr: &Expr,
        object: &Expr,
        args: &[Expr],
        state: &mut State,
        overflow: bool,
    ) -> Value {
        let object_value = self.eval_expr(object, state, overflow);
        self.consume_value(&object_value, state, object.span);
        for arg in args {
            let value = self.eval_expr(arg, state, false);
            self.consume_value(&value, state, arg.span);
        }
        let ty = self.expr_ty(expr);
        let interval = matches!(ty, Ty::Int(_)).then(|| Interval::from_type(&ty));
        let float_interval = ty
            .is_float()
            .then(|| super::float_domain::FloatInterval::from_type(&ty));
        Value {
            interval,
            float_interval,
            secret: object_value.secret,
            ..Value::plain()
        }
    }
}
