use super::Checker;
use bpc_parser::ast::{Block, Expr, ExprKind, Literal, MatchArm, Pattern, UnaryOp};
use bpc_resolver::DefKind;
use bpc_typecheck::Ty;
use std::collections::BTreeSet;

impl Checker<'_> {
    pub(crate) fn check_block(&mut self, block: &Block) -> bool {
        let mut diverges = false;
        let mut reported = false;
        for statement in &block.statements {
            if diverges && !reported {
                let fix = Self::removal_fix("remove unreachable statement", statement.span);
                self.error_with_fix(
                    "E0405",
                    "unreachable statement after unconditional exit".to_owned(),
                    statement.span,
                    "remove the statement or move it before the exit",
                    fix,
                );
                reported = true;
            }
            let statement_diverges = self.check_stmt(statement);
            diverges |= statement_diverges;
        }
        diverges
    }

    pub(crate) fn check_expr(&mut self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Literal(Literal::Int(text)) => {
                self.check_int_literal(expr.span, text, false);
                false
            }
            ExprKind::Literal(_) | ExprKind::Identifier(_) => false,
            ExprKind::Binary { left, right, .. } => {
                let left_diverges = self.check_expr(left);
                let right_diverges = self.check_expr(right);
                left_diverges || right_diverges
            }
            ExprKind::Unary { op, operand } => {
                if *op == UnaryOp::Negate
                    && let ExprKind::Literal(Literal::Int(text)) = &operand.kind
                {
                    self.check_int_literal(expr.span, text, true);
                    return false;
                }
                self.check_expr(operand)
            }
            ExprKind::Call { callee, args } => {
                let mut diverges = self.check_expr(callee);
                for arg in args {
                    diverges |= self.check_expr(arg);
                }
                diverges
            }
            ExprKind::Member { object, .. } => self.check_expr(object),
            ExprKind::Index { object, index } => {
                let object_diverges = self.check_expr(object);
                let index_diverges = self.check_expr(index);
                object_diverges || index_diverges
            }
            ExprKind::Array(elements) => {
                let mut diverges = false;
                for element in elements {
                    diverges |= self.check_expr(element);
                }
                diverges
            }
            ExprKind::StructLiteral { fields, .. } => {
                let mut diverges = false;
                for field in fields {
                    diverges |= self.check_expr(&field.value);
                }
                diverges
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.check_expr(condition);
                let then_diverges = self.check_block(then_branch);
                let else_diverges = else_branch
                    .as_ref()
                    .is_some_and(|branch| self.check_expr(branch));
                then_diverges && else_diverges
            }
            ExprKind::Match { scrutinee, arms } => {
                self.check_expr(scrutinee);
                self.check_match(scrutinee, arms)
            }
            ExprKind::Block(block) => self.check_block(block),
            ExprKind::Range { start, end, .. } => {
                let mut diverges = false;
                if let Some(start) = start {
                    diverges |= self.check_expr(start);
                }
                if let Some(end) = end {
                    diverges |= self.check_expr(end);
                }
                diverges
            }
            ExprKind::Assign { target, value, .. } => {
                let target_diverges = self.check_expr(target);
                let value_diverges = self.check_expr(value);
                target_diverges || value_diverges
            }
            ExprKind::Return(value) => {
                if let Some(value) = value {
                    self.check_expr(value);
                }
                true
            }
            ExprKind::Break | ExprKind::Continue => true,
            ExprKind::Try(inner) | ExprKind::Paren(inner) => self.check_expr(inner),
            ExprKind::Cast { operand, .. } => self.check_expr(operand),
            ExprKind::Sizeof(operand) | ExprKind::Alignof(operand) => {
                if let bpc_parser::ast::SizeofOperand::Expr(inner) = operand {
                    self.check_expr(inner);
                }
                false
            }
        }
    }

    fn check_match(&mut self, scrutinee: &Expr, arms: &[MatchArm]) -> bool {
        let scrutinee_ty = self
            .checked
            .ty_of_expr(scrutinee)
            .cloned()
            .unwrap_or(Ty::Any);
        let mut coverage = Coverage::default();
        let mut all_diverge = true;
        for arm in arms {
            let unguarded = arm.guard.is_none();
            if coverage.wildcard {
                let fix = Self::removal_fix("remove unreachable match arm", arm.span);
                self.error_with_fix(
                    "E0402",
                    "match arm is unreachable after a catch-all pattern".to_owned(),
                    arm.body.span,
                    "remove the arm or move the catch-all pattern last",
                    fix,
                );
            }
            if coverage.record(&arm.pattern, unguarded) {
                let fix = Self::removal_fix("remove duplicate match arm", arm.span);
                self.error_with_fix(
                    "E0403",
                    "duplicate match arm pattern".to_owned(),
                    arm.body.span,
                    "remove the arm that repeats an earlier pattern",
                    fix,
                );
            }
            if let Some(guard) = &arm.guard {
                self.check_expr(guard);
            }
            all_diverge &= self.check_expr(&arm.body);
        }
        if !coverage.wildcard {
            self.check_exhaustive(&scrutinee_ty, scrutinee.span, &coverage);
        }
        all_diverge
    }

    fn check_exhaustive(
        &mut self,
        scrutinee_ty: &Ty,
        span: bpc_diagnostics::ByteSpan,
        coverage: &Coverage,
    ) {
        match scrutinee_ty {
            Ty::Any => {}
            Ty::Named(def_id) if self.is_enum(*def_id) => {
                let missing: Vec<String> = self
                    .resolution
                    .variants_of(*def_id)
                    .map(|def| def.name().to_owned())
                    .filter(|name| !coverage.variants.contains(name))
                    .collect();
                if !missing.is_empty() {
                    let list = missing.join(", ");
                    self.error(
                        "E0401",
                        format!("non-exhaustive match, missing variants: {list}"),
                        span,
                        "add arms for every enum variant or a `_` arm",
                    );
                }
            }
            Ty::Bool => {
                if !(coverage.bools.contains(&true) && coverage.bools.contains(&false)) {
                    self.error(
                        "E0401",
                        "non-exhaustive match, cover both `true` and `false`".to_owned(),
                        span,
                        "add the missing boolean arm or a `_` arm",
                    );
                }
            }
            _ => {
                self.error(
                    "E0401",
                    "non-exhaustive match, add a `_` arm".to_owned(),
                    span,
                    "handle all possible values with a catch-all arm",
                );
            }
        }
    }

    fn is_enum(&self, def_id: bpc_resolver::DefId) -> bool {
        self.resolution
            .def(def_id)
            .is_some_and(|def| def.kind() == DefKind::EnumType)
    }
}

#[derive(Default)]
struct Coverage {
    wildcard: bool,
    variants: BTreeSet<String>,
    bools: BTreeSet<bool>,
    literals: BTreeSet<String>,
}

impl Coverage {
    fn record(&mut self, pattern: &Pattern, unguarded: bool) -> bool {
        if !unguarded {
            return false;
        }
        match pattern {
            Pattern::Wildcard | Pattern::Identifier(_) => {
                self.wildcard = true;
                false
            }
            Pattern::Literal(Literal::Bool(value)) => !self.bools.insert(*value),
            Pattern::Literal(literal) => !self.literals.insert(format!("{literal:?}")),
            Pattern::Path(segments) => match segments.get(1) {
                Some(second) => !self.variants.insert(second.clone()),
                None => false,
            },
        }
    }
}
