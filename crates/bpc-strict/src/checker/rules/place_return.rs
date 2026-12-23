use super::Rules;
use super::domain::{RootRef, State};
use super::expr::ResourceRef;
use bpc_parser::ast::Expr;
use bpc_typecheck::Ty;
impl Rules<'_> {
    pub fn eval_return(&mut self, expr: &Expr, value: Option<&Expr>, state: &mut State) {
        let mut returned: Option<super::domain::Interval> = None;
        if let Some(value_expr) = value {
            let mut result = self.eval_expr(value_expr, state, false);
            if result.unchecked.is_some() {
                result.unchecked = None;
            }
            returned.clone_from(&result.interval);
            if self.return_ty.is_float() {
                let source_ty = self.expr_ty(value_expr);
                let interval = Self::float_of(&result, &source_ty);
                self.check_float_value(value_expr.span, &interval, "returned value");
            }
            if let Some(range) = self.return_range.clone() {
                self.check_range_value(
                    result.interval.as_ref(),
                    &range,
                    value_expr.span,
                    "returned value",
                );
            }
            if matches!(self.return_ty, Ty::Ref(_) | Ty::MutRef(_) | Ty::Ptr(_))
                && result.ref_root == Some(RootRef::Local)
            {
                self.report(
                    "E0417",
                    "cannot return a reference or pointer to a local value".to_owned(),
                    value_expr.span,
                    "return an owned value or a reference passed into the function",
                );
            }
            if let Some(ResourceRef::Owned(source)) = result.resource {
                self.resource_transfer(source, state);
            }
        }
        if !self.current_clauses.is_empty() {
            let clauses = self.current_clauses.clone();
            let params = self.current_params.clone();
            super::extended::check_ensures(
                self,
                &clauses,
                &params,
                returned.as_ref(),
                state,
                expr.span,
            );
        }
        self.check_leaks(state, expr.span);
    }
}
