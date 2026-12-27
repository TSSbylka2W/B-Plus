use super::Checker;
use super::borrow::type_may_hold_ref;
use super::borrow_path::BorrowPath;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, ExprKind, SizeofOperand};
use std::collections::BTreeSet;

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
                if matches!(expected_ty, Ty::Array { length: None, .. }) {
                    let origins = self.place_paths(expr);
                    if origins.is_empty() && !self.declaring_global {
                        self.error(
                            "E0334",
                            "slice must borrow a named array value".to_owned(),
                            expr.span,
                            "create a slice from a local or global array variable",
                        );
                    } else {
                        self.set_origins(expr.span, origins);
                    }
                }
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

    fn with_origins(&mut self, span: ByteSpan, ty: Ty, origins: BTreeSet<BorrowPath>) -> Ty {
        if type_may_hold_ref(&ty) {
            self.set_origins(span, origins);
        }
        ty
    }

    fn origins_from(&self, spans: &[ByteSpan]) -> BTreeSet<BorrowPath> {
        let mut origins = BTreeSet::new();
        for span in spans {
            origins.extend(self.expr_origins(*span));
        }
        origins
    }

    fn origin_from_one(&mut self, span: ByteSpan, ty: Ty, source: ByteSpan) -> Ty {
        let origins = self.expr_origins(source);
        self.with_origins(span, ty, origins)
    }

    pub(crate) fn infer_expr(&mut self, expr: &Expr, expected: Option<&Ty>) -> Ty {
        let place_node = matches!(
            &expr.kind,
            ExprKind::Identifier(_) | ExprKind::Member { .. } | ExprKind::Index { .. }
        );
        let reset = !place_node && self.skip_place_checks > 0;
        let saved = if reset {
            std::mem::replace(&mut self.skip_place_checks, 0)
        } else {
            0
        };
        let ty = self.infer_expr_kind(expr, expected);
        if reset {
            self.skip_place_checks = saved;
        }
        ty
    }

    fn infer_expr_kind(&mut self, expr: &Expr, expected: Option<&Ty>) -> Ty {
        match &expr.kind {
            ExprKind::Literal(literal) => Self::literal_type(literal, expected),
            ExprKind::Identifier(name) => self.infer_identifier_read(name, expr.span),
            ExprKind::Binary { op, left, right } => self.infer_binary(*op, left, right, expected),
            ExprKind::Unary { op, operand } => {
                self.infer_unary_expr(*op, operand, expected, expr.span)
            }
            ExprKind::Call { callee, args } => {
                let ty = self.infer_call(
                    callee,
                    args,
                    expr.span,
                    expr.named_arguments.as_ref(),
                );
                let arena = matches!(
                    &callee.kind,
                    ExprKind::Identifier(name) if name == "__bpc_arena_alloc"
                );
                let origins = if arena {
                    BTreeSet::new()
                } else {
                    let spans: Vec<ByteSpan> = args.iter().map(|arg| arg.span).collect();
                    self.origins_from(&spans)
                };
                self.with_origins(expr.span, ty, origins)
            }
            ExprKind::Member { object, name } => self.infer_member_place(expr, object, name),
            ExprKind::Index { object, index } => self.infer_index_place(expr, object, index),
            ExprKind::Array(elements) => {
                let ty = self.infer_array(elements, expected);
                let spans: Vec<ByteSpan> = elements.iter().map(|element| element.span).collect();
                let origins = self.origins_from(&spans);
                self.with_origins(expr.span, ty, origins)
            }
            ExprKind::ArrayRepeat { element, count } => {
                let ty = self.infer_array_repeat(element, *count, expected);
                let origins = self.origins_from(&[element.span]);
                self.with_origins(expr.span, ty, origins)
            }
            ExprKind::StructLiteral { name, fields } => {
                let ty = self.infer_struct_literal(name, fields);
                let spans: Vec<ByteSpan> = fields.iter().map(|field| field.value.span).collect();
                let origins = self.origins_from(&spans);
                self.with_origins(expr.span, ty, origins)
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let ty = self.infer_if(condition, then_branch, else_branch.as_deref());
                let mut spans = vec![then_branch.span];
                if let Some(branch) = else_branch {
                    spans.push(branch.span);
                }
                let origins = self.origins_from(&spans);
                self.with_origins(expr.span, ty, origins)
            }
            ExprKind::Match { scrutinee, arms } => {
                let ty = self.infer_match(scrutinee, arms);
                let spans: Vec<ByteSpan> = arms.iter().map(|arm| arm.body.span).collect();
                let origins = self.origins_from(&spans);
                self.with_origins(expr.span, ty, origins)
            }
            ExprKind::Block(block) => {
                let ty = self.check_block(block);
                self.copy_origins(block.span, expr.span);
                ty
            }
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
            ExprKind::Try(inner) => self.infer_try(inner, expected, expr.span),
            ExprKind::Paren(inner) => {
                let ty = self.check_expr(inner, expected);
                self.copy_origins(inner.span, expr.span);
                ty
            }
            ExprKind::Cast { operand, target } => {
                let ty = self.infer_cast(operand, target);
                let origins = self.expr_origins(operand.span);
                self.set_origins(expr.span, origins);
                ty
            }
            ExprKind::Sizeof(operand) | ExprKind::Alignof(operand) => self.infer_sizeof(operand),
        }
    }

    fn infer_try(&mut self, inner: &Expr, expected: Option<&Ty>, span: ByteSpan) -> Ty {
        self.error(
            "E0311",
            "`?` may only be used in a function returning `Result` or `Option`".to_owned(),
            span,
            "return `Result` or `Option` from this function, or handle the error with `match`",
        );
        let ty = self.check_expr(inner, expected);
        self.copy_origins(inner.span, span);
        ty
    }

    fn infer_identifier_read(&mut self, name: &str, span: ByteSpan) -> Ty {
        let ty = self.infer_identifier(name);
        if name == "Self" {
            return ty;
        }
        if self.bounded_functions.contains_key(name) && !self.bounded_callee_direct {
            self.error(
                "E0323",
                format!("function `{name}` with bounded slice parameters must be called directly"),
                span,
                "call the function by name so its slice bounds can be checked at the call site",
            );
        }
        if self.skip_place_checks == 0 {
            self.check_read_conflict(name, span);
        }
        let origins = self.lookup(name).map_or_default(|binding| binding.origins);
        self.set_origins(span, origins);
        ty
    }

    fn infer_member_place(&mut self, expr: &Expr, object: &Expr, name: &str) -> Ty {
        let outer = self.skip_place_checks;
        self.skip_place_checks = outer.saturating_add(1);
        let ty = self.infer_member(object, name, expr.span);
        self.skip_place_checks = outer;
        if outer == 0 {
            let paths = self.place_paths(expr);
            self.check_read_paths(&paths, expr.span);
        }
        self.origin_from_one(expr.span, ty, object.span)
    }

    fn infer_index_place(&mut self, expr: &Expr, object: &Expr, index: &Expr) -> Ty {
        let outer = self.skip_place_checks;
        self.skip_place_checks = outer.saturating_add(1);
        let ty = self.infer_index(object, index, expr.span);
        self.skip_place_checks = outer;
        if outer == 0 {
            let paths = self.place_paths(expr);
            self.check_read_paths(&paths, expr.span);
        }
        self.origin_from_one(expr.span, ty, object.span)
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
}

fn is_implicit_endian(expected: &Ty, actual: &Ty) -> bool {
    match (expected, actual) {
        (Ty::Int(left), Ty::Int(right)) => left.is_big_endian() != right.is_big_endian(),
        _ => false,
    }
}
