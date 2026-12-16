use super::Checker;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Block, Expr, ExprKind, MatchArm, SizeofOperand};

impl Checker<'_> {
    pub(crate) fn check_expr(&mut self, expr: &Expr, expected: Option<&Ty>) -> Ty {
        self.check_expr_with(
            expr,
            expected,
            "E0301",
            "change the value to match the expected type",
        )
    }

    pub(crate) fn check_expr_with(
        &mut self,
        expr: &Expr,
        expected: Option<&Ty>,
        code: &str,
        help: &str,
    ) -> Ty {
        let actual = self.infer_expr(expr, expected);
        if let Some(expected_ty) = expected {
            if expected_ty.coerces_from_array(&actual) {
                self.types.insert(expr.span, actual);
                self.coerced.insert(expr.span, expected_ty.clone());
                return expected_ty.clone();
            }
            if !expected_ty.compatible_with(&actual) {
                self.types.insert(expr.span, actual.clone());
                if is_implicit_endian(expected_ty, &actual) {
                    self.mismatch(
                        "E0324",
                        expected_ty,
                        &actual,
                        expr.span,
                        "use an explicit cast between big-endian and native integers",
                    );
                } else {
                    self.mismatch(code, expected_ty, &actual, expr.span, help);
                }
                return actual;
            }
        }
        self.types.insert(expr.span, actual.clone());
        actual
    }

    pub(crate) fn infer_expr(&mut self, expr: &Expr, expected: Option<&Ty>) -> Ty {
        match &expr.kind {
            ExprKind::Literal(literal) => Self::literal_type(literal, expected),
            ExprKind::Identifier(name) => self.infer_identifier(name),
            ExprKind::Binary { op, left, right } => self.infer_binary(*op, left, right, expected),
            ExprKind::Unary { op, operand } => self.infer_unary(*op, operand, expected),
            ExprKind::Call { callee, args } => self.infer_call(callee, args),
            ExprKind::Member { object, name } => self.infer_member(object, name, expr.span),
            ExprKind::Index { object, index } => self.infer_index(object, index, expr.span),
            ExprKind::Array(elements) => self.infer_array(elements, expected),
            ExprKind::StructLiteral { name, fields } => self.infer_struct_literal(name, fields),
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => self.infer_if(condition, then_branch, else_branch.as_deref()),
            ExprKind::Match { scrutinee, arms } => self.infer_match(scrutinee, arms),
            ExprKind::Block(block) => self.check_block(block),
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.check_expr(start, None);
                }
                if let Some(end) = end {
                    self.check_expr(end, None);
                }
                Ty::Any
            }
            ExprKind::Assign { target, op, value } => self.infer_assign(target, *op, value),
            ExprKind::Return(value) => self.infer_return(value.as_deref(), expr.span),
            ExprKind::Break | ExprKind::Continue => {
                if self.loop_depth == 0 {
                    self.error(
                        "E0312",
                        "loop control keyword used outside of a loop".to_owned(),
                        expr.span,
                        "use `break` or `continue` only inside a loop",
                    );
                }
                Ty::Never
            }
            ExprKind::Try(inner) | ExprKind::Paren(inner) => self.check_expr(inner, expected),
            ExprKind::Cast { operand, target } => self.infer_cast(operand, target),
            ExprKind::Sizeof(operand) | ExprKind::Alignof(operand) => self.infer_sizeof(operand),
        }
    }

    fn infer_sizeof(&mut self, operand: &SizeofOperand) -> Ty {
        match operand {
            SizeofOperand::Type(target) => {
                let _ = self.resolve_type(target);
            }
            SizeofOperand::Expr(inner) => {
                let is_type_name = if let ExprKind::Identifier(name) = &inner.kind {
                    self.lookup(name).is_none()
                        && self
                            .resolution
                            .lookup_from_root(name)
                            .and_then(|def| self.resolution.def(def))
                            .is_some_and(|def| def.kind().is_type())
                } else {
                    false
                };
                if !is_type_name {
                    let _ = self.check_expr(inner, None);
                }
            }
        }
        Ty::Int(crate::ty::IntKind::I64)
    }

    fn infer_identifier(&self, name: &str) -> Ty {
        if name == "Self" {
            return Ty::Any;
        }
        self.lookup_ty(name).unwrap_or(Ty::Any)
    }

    fn infer_if(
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

    fn infer_match(&mut self, scrutinee: &Expr, arms: &[MatchArm]) -> Ty {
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

fn is_implicit_endian(expected: &Ty, actual: &Ty) -> bool {
    match (expected, actual) {
        (Ty::Int(left), Ty::Int(right)) => left.is_big_endian() != right.is_big_endian(),
        _ => false,
    }
}
