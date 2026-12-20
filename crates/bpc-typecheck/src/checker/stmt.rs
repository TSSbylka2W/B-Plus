use super::Checker;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{AssignOp, Block, ExprKind, Pattern, Stmt, StmtKind};
use bpc_resolver::DefKind;

impl Checker<'_> {
    pub(crate) fn check_block(&mut self, block: &Block) -> Ty {
        self.push_scope();
        let mut result = Ty::Void;
        let mut last_expr = None;
        for statement in &block.statements {
            result = self.check_stmt(statement);
            last_expr = match &statement.kind {
                StmtKind::Expr(expr) => Some(expr),
                _ => None,
            };
        }
        self.check_block_result_escape(last_expr);
        self.pop_scope();
        if let Some(expr) = last_expr {
            self.copy_origins(expr.span, block.span);
        }
        result
    }

    pub(crate) fn check_stmt(&mut self, statement: &Stmt) -> Ty {
        self.clear_temp_borrows();
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                let annotated = let_stmt.ty.as_ref().map(|ty| self.resolve_type(ty));
                let init_ty = let_stmt
                    .init
                    .as_ref()
                    .map(|init| self.check_expr(init, annotated.as_ref()));
                let ty = annotated.or(init_ty).unwrap_or(Ty::Any);
                self.reject_view_value(&ty, statement.span);
                let origins = let_stmt
                    .init
                    .as_ref()
                    .map_or_default(|init| self.expr_origins(init.span));
                self.bind_let_at(let_stmt, ty, statement.span, origins);
                Ty::Void
            }
            StmtKind::Expr(expr) => self.check_expr(expr, None),
            StmtKind::ForRange(for_range) => {
                let start_ty = self.check_expr(&for_range.start, None);
                if !start_ty.is_integer() && !matches!(start_ty, Ty::Any) {
                    let name = self.ty_name(&start_ty);
                    self.error(
                        "E0317",
                        format!("range bound must be an integer, found `{name}`"),
                        for_range.start.span,
                        "use integer expressions for both range bounds",
                    );
                }
                self.check_expr(&for_range.end, Some(&start_ty));
                self.push_scope();
                let loop_ty = if start_ty.is_integer() {
                    start_ty
                } else {
                    Ty::Int(crate::ty::IntKind::I64)
                };
                self.bind(&for_range.name, loop_ty, false);
                self.loop_depth += 1;
                self.check_block(&for_range.body);
                self.loop_depth -= 1;
                self.pop_scope();
                Ty::Void
            }
            StmtKind::ForC(for_c) => {
                self.push_scope();
                self.check_for_c_init(&for_c.init);
                self.check_bool(
                    &for_c.condition,
                    "use a boolean expression for the loop condition",
                );
                self.check_stmt(&for_c.step);
                self.loop_depth += 1;
                self.check_block(&for_c.body);
                self.loop_depth -= 1;
                self.pop_scope();
                Ty::Void
            }
            StmtKind::While { condition, body } => {
                self.check_bool(condition, "use a boolean expression for the loop condition");
                self.loop_depth += 1;
                self.check_block(body);
                self.loop_depth -= 1;
                Ty::Void
            }
            StmtKind::Loop(body) => {
                self.loop_depth += 1;
                self.check_block(body);
                self.loop_depth -= 1;
                Ty::Void
            }
        }
    }

    fn check_bool(&mut self, condition: &bpc_parser::ast::Expr, help: &str) -> Ty {
        let bool_ty = Ty::Bool;
        self.check_expr_with(condition, Some(&bool_ty), "E0313", help)
    }

    fn check_for_c_init(&mut self, statement: &Stmt) {
        let StmtKind::Expr(expr) = &statement.kind else {
            self.check_stmt(statement);
            return;
        };
        let ExprKind::Assign {
            target,
            op: AssignOp::Assign,
            value,
        } = &expr.kind
        else {
            self.check_stmt(statement);
            return;
        };
        let ExprKind::Identifier(name) = &target.kind else {
            self.check_stmt(statement);
            return;
        };
        if self.lookup(name).is_some() {
            self.check_stmt(statement);
            return;
        }
        let ty = self.check_expr(value, None);
        self.types.insert(target.span, ty.clone());
        self.types.insert(expr.span, Ty::Void);
        self.bind(name, ty, true);
    }

    pub(crate) fn check_pattern(&mut self, pattern: &Pattern, scrutinee: &Ty, span: ByteSpan) {
        match pattern {
            Pattern::Wildcard => {}
            Pattern::Identifier(name) => self.bind(name, scrutinee.clone(), false),
            Pattern::Literal(literal) => {
                let literal_ty = Self::literal_type(literal, Some(scrutinee));
                if !scrutinee.compatible_with(&literal_ty) {
                    self.mismatch(
                        "E0301",
                        scrutinee,
                        &literal_ty,
                        span,
                        "use a pattern that matches the scrutinee type",
                    );
                }
            }
            Pattern::Path(segments) => self.check_path_pattern(segments, scrutinee, span),
            Pattern::Variant { path, fields } => {
                let Some(first) = path.first() else {
                    return;
                };
                let Some(def_id) = self.resolution.lookup_from_root(first) else {
                    return;
                };
                let is_enum = self
                    .resolution
                    .def(def_id)
                    .is_some_and(|def| def.kind() == DefKind::EnumType);
                if !is_enum {
                    return;
                }
                let matched = matches!(scrutinee, Ty::Named(id) if *id == def_id)
                    || matches!(scrutinee, Ty::Any);
                if !matched {
                    self.mismatch(
                        "E0301",
                        scrutinee,
                        &Ty::Named(def_id),
                        span,
                        "use an enum pattern of the scrutinee type",
                    );
                }
                let payload = path
                    .get(1)
                    .and_then(|name| self.enum_variant_fields(def_id, name));
                for (index, field) in fields.iter().enumerate() {
                    let field_ty = payload
                        .as_ref()
                        .and_then(|types| types.get(index))
                        .cloned()
                        .unwrap_or(Ty::Any);
                    self.check_pattern(field, &field_ty, span);
                }
                if let Some(payload) = payload
                    && payload.len() != fields.len()
                {
                    self.error(
                        "E0305",
                        format!(
                            "variant pattern expects {} field(s), found {}",
                            payload.len(),
                            fields.len()
                        ),
                        span,
                        "match the payload arity declared by the variant",
                    );
                }
            }
        }
    }

    fn check_path_pattern(&mut self, segments: &[String], scrutinee: &Ty, span: ByteSpan) {
        let Some(first) = segments.first() else {
            return;
        };
        let Some(def_id) = self.resolution.lookup_from_root(first) else {
            return;
        };
        let is_enum = self
            .resolution
            .def(def_id)
            .is_some_and(|def| def.kind() == DefKind::EnumType);
        if !is_enum {
            return;
        }
        let matched =
            matches!(scrutinee, Ty::Named(id) if *id == def_id) || matches!(scrutinee, Ty::Any);
        if !matched {
            self.mismatch(
                "E0301",
                scrutinee,
                &Ty::Named(def_id),
                span,
                "use an enum pattern of the scrutinee type",
            );
        }
        if let Some(name) = segments.get(1)
            && self
                .enum_variant_fields(def_id, name)
                .is_some_and(|fields| !fields.is_empty())
        {
            self.error(
                "E0305",
                format!("pattern variant `{name}` needs payload fields"),
                span,
                "write the variant payload pattern such as `Enum.Variant(_)`",
            );
        }
    }
}
