use super::Checker;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Block, Expr, MatchArm};

impl Checker<'_> {
    pub(super) fn infer_if(
        &mut self,
        condition: &Expr,
        then_branch: &Block,
        else_branch: Option<&Expr>,
    ) -> Ty {
        let bool_ty = Ty::Bool;
        self.check_expr_with(
            condition,
            Some(&bool_ty),
            "E0313",
            "use a boolean expression as the condition",
        );
        let then_ty = self.check_block(then_branch);
        let Some(else_expr) = else_branch else {
            return Ty::Void;
        };
        let else_span = else_expr.span;
        let else_ty = self.check_expr(else_expr, None);
        self.unify_branch(
            then_ty,
            else_ty,
            else_span,
            "E0301",
            "make both branches of the if expression have the same type",
        )
    }

    pub(super) fn infer_match(&mut self, scrutinee: &Expr, arms: &[MatchArm]) -> Ty {
        let scrutinee_ty = self.check_expr(scrutinee, None);
        let mut result: Option<Ty> = None;
        let bool_ty = Ty::Bool;
        for arm in arms {
            self.push_scope();
            self.check_pattern(&arm.pattern, &scrutinee_ty, arm.body.span);
            if let Some(guard) = &arm.guard {
                self.check_expr_with(
                    guard,
                    Some(&bool_ty),
                    "E0313",
                    "use a boolean expression as the match guard",
                );
            }
            let arm_ty = self.check_expr(&arm.body, None);
            self.pop_scope();
            result = Some(match result {
                None => arm_ty,
                Some(current) => self.unify_branch(
                    current,
                    arm_ty,
                    arm.body.span,
                    "E0314",
                    "make all match arms return the same type",
                ),
            });
        }
        result.unwrap_or(Ty::Void)
    }

    pub(crate) fn unify_branch(
        &mut self,
        first: Ty,
        second: Ty,
        span: ByteSpan,
        code: &str,
        help: &str,
    ) -> Ty {
        if matches!(first, Ty::Never) {
            return second;
        }
        if matches!(second, Ty::Never) {
            return first;
        }
        if first.compatible_with(&second) {
            return first;
        }
        self.mismatch(code, &first, &second, span, help);
        first
    }
}
