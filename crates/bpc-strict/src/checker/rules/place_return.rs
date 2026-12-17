use super::Rules;
use super::domain::{RootRef, State};
use super::expr::ResourceRef;
use bpc_parser::ast::Expr;
use bpc_typecheck::Ty;
impl Rules<'_> {
    pub fn eval_return(&mut self, expr: &Expr, value: Option<&Expr>, state: &mut State) {
        if let Some(value_expr) = value {
            let mut result = self.eval_expr(value_expr, state, false);
            if result.unchecked.is_some() {
                result.unchecked = None;
            }
            if matches!(self.return_ty, Ty::Ref(_) | Ty::MutRef(_))
                && result.ref_root == Some(RootRef::Local)
            {
                self.report(
                    "E0417",
                    "cannot return a reference to a local value".to_owned(),
                    value_expr.span,
                    "return an owned value or a reference passed into the function",
                );
            }
            if let Some(ResourceRef::Owned(source)) = result.resource {
                self.resource_transfer(source, state);
            }
        }
        self.check_leaks(state, expr.span);
    }
}
