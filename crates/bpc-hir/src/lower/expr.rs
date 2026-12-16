use super::{Binding, Lowerer};
use crate::expr::{HirExpr, HirExprKind, HirFieldInit, HirLiteral};
use crate::module::{BuiltinFunction, HirFunctionKind};
use crate::stmt::HirArm;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, ExprKind, FieldInit, MatchArm};
use bpc_typecheck::Ty;

impl Lowerer<'_> {
    pub fn lower_expr(&mut self, expr: &Expr) -> HirExpr {
        let ty = self.ty_of_expr(expr);
        let kind = self.lower_expr_kind(expr);
        if let Some(coerced) = self.checked.coerced_type(expr.span).cloned() {
            let source = Box::new(HirExpr::new(kind, ty, expr.span));
            return HirExpr::new(HirExprKind::Slice(source), coerced, expr.span);
        }
        HirExpr::new(kind, ty, expr.span)
    }

    fn lower_expr_kind(&mut self, expr: &Expr) -> HirExprKind {
        match &expr.kind {
            ExprKind::Literal(literal) => {
                HirExprKind::Literal(self.lower_literal(literal, expr.span))
            }
            ExprKind::Identifier(name) => self.lower_identifier(name, expr.span),
            ExprKind::Binary { op, left, right } => HirExprKind::Binary {
                op: *op,
                left: Box::new(self.lower_expr(left)),
                right: Box::new(self.lower_expr(right)),
            },
            ExprKind::Unary { op, operand } => HirExprKind::Unary {
                op: *op,
                operand: Box::new(self.lower_expr(operand)),
            },
            ExprKind::Call { callee, args } => self.lower_call(callee, args),
            ExprKind::Member { object, name } => self.lower_member(object, name, expr.span),
            ExprKind::Index { object, index } => HirExprKind::Index {
                object: Box::new(self.lower_expr(object)),
                index: Box::new(self.lower_expr(index)),
            },
            ExprKind::Array(elements) => HirExprKind::Array(
                elements
                    .iter()
                    .map(|element| self.lower_expr(element))
                    .collect(),
            ),
            ExprKind::StructLiteral { name, fields } => {
                self.lower_struct_literal(name, fields, expr.span)
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => HirExprKind::If {
                condition: Box::new(self.lower_expr(condition)),
                then_block: self.lower_block(then_branch),
                else_branch: else_branch
                    .as_ref()
                    .map(|branch| Box::new(self.lower_expr(branch))),
            },
            ExprKind::Match { scrutinee, arms } => self.lower_match(scrutinee, arms),
            ExprKind::Block(block) => HirExprKind::Block(self.lower_block(block)),
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => HirExprKind::Range {
                start: start.as_ref().map(|expr| Box::new(self.lower_expr(expr))),
                end: end.as_ref().map(|expr| Box::new(self.lower_expr(expr))),
                inclusive: *inclusive,
            },
            ExprKind::Assign { target, op, value } => HirExprKind::Assign {
                target: Box::new(self.lower_expr(target)),
                op: *op,
                value: Box::new(self.lower_expr(value)),
            },
            ExprKind::Return(value) => {
                HirExprKind::Return(value.as_ref().map(|value| Box::new(self.lower_expr(value))))
            }
            ExprKind::Break => HirExprKind::Break,
            ExprKind::Continue => HirExprKind::Continue,
            ExprKind::Try(inner) => HirExprKind::Try(Box::new(self.lower_expr(inner))),
            ExprKind::Paren(inner) => self.lower_expr(inner).kind,
            ExprKind::Cast { operand, .. } => HirExprKind::Cast {
                operand: Box::new(self.lower_expr(operand)),
                target: self.ty_of_expr(expr),
            },
        }
    }

    fn lower_call(&mut self, callee: &Expr, args: &[Expr]) -> HirExprKind {
        if self.is_len_builtin(callee)
            && args.len() == 1
            && let Ty::Array {
                length: Some(length),
                ..
            } = self.ty_of_expr(&args[0])
        {
            return HirExprKind::Literal(HirLiteral::Int {
                value: u128::from(length),
                text: length.to_string(),
            });
        }
        HirExprKind::Call {
            callee: Box::new(self.lower_expr(callee)),
            args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
        }
    }

    fn is_len_builtin(&self, callee: &Expr) -> bool {
        let ExprKind::Identifier(name) = &callee.kind else {
            return false;
        };
        if name != "len" || self.lookup_binding(name).is_some() {
            return false;
        }
        let def = self
            .references
            .get(&callee.span)
            .copied()
            .or_else(|| self.resolution.lookup_from_root(name));
        let Some(def) = def else {
            return false;
        };
        self.function_ids
            .get(&def)
            .and_then(|id| self.functions.get(id.index()))
            .is_some_and(|function| function.kind == HirFunctionKind::Builtin(BuiltinFunction::Len))
    }

    fn lower_identifier(&self, name: &str, span: ByteSpan) -> HirExprKind {
        if let Some(binding) = self.lookup_binding(name) {
            return match binding {
                Binding::Local(id) => HirExprKind::Local(id),
                Binding::Global(id) => HirExprKind::Global(id),
            };
        }
        if let Some(def) = self.references.get(&span).copied() {
            if let Some(id) = self.function_ids.get(&def).copied() {
                return HirExprKind::Function(id);
            }
            if let Some(id) = self.global_ids.get(&def).copied() {
                return HirExprKind::Global(id);
            }
            return HirExprKind::Opaque {
                name: name.to_owned(),
                def: Some(def),
            };
        }
        if let Some(def) = self.resolution.lookup_from_root(name) {
            if let Some(id) = self.function_ids.get(&def).copied() {
                return HirExprKind::Function(id);
            }
            if let Some(id) = self.global_ids.get(&def).copied() {
                return HirExprKind::Global(id);
            }
            return HirExprKind::Opaque {
                name: name.to_owned(),
                def: Some(def),
            };
        }
        HirExprKind::Opaque {
            name: name.to_owned(),
            def: None,
        }
    }

    fn lower_member(&mut self, object: &Expr, name: &str, span: ByteSpan) -> HirExprKind {
        if let ExprKind::Identifier(base) = &object.kind
            && let Some(def) = self.resolution.lookup_from_root(base)
            && let Some(enum_id) = self.enum_ids.get(&def).copied()
        {
            let variant = self.enum_variant_index(enum_id, name).unwrap_or_else(|| {
                self.error(
                    "E0504",
                    format!("enum variant `{name}` was not found"),
                    span,
                    "use a variant declared in the enum",
                );
                0
            });
            return HirExprKind::EnumVariant { enum_id, variant };
        }
        let object_ty = self.ty_of_expr(object);
        let lowered = Box::new(self.lower_expr(object));
        let index = self.field_index(&object_ty, name);
        if matches!(object_ty, Ty::Named(_)) && index.is_none() {
            self.error(
                "E0503",
                format!("field `{name}` was not found on the struct"),
                span,
                "use a field declared in the struct",
            );
        }
        HirExprKind::Field {
            object: lowered,
            name: name.to_owned(),
            index,
        }
    }

    fn field_index(&self, object_ty: &Ty, name: &str) -> Option<u32> {
        let Ty::Named(def) = object_ty else {
            return None;
        };
        let struct_id = self.struct_ids.get(def).copied()?;
        let fields = &self.structs.get(struct_id.index())?.fields;
        let position = fields.iter().position(|field| field.name == name)?;
        u32::try_from(position).ok()
    }

    fn lower_struct_literal(
        &mut self,
        name: &str,
        fields: &[FieldInit],
        span: ByteSpan,
    ) -> HirExprKind {
        let struct_id = self
            .resolution
            .lookup_from_root(name)
            .and_then(|def| self.struct_ids.get(&def).copied());
        let Some(struct_id) = struct_id else {
            self.error(
                "E0501",
                format!("struct `{name}` has no HIR layout"),
                span,
                "declare the struct at module scope",
            );
            for field in fields {
                let _ = self.lower_expr(&field.value);
            }
            return HirExprKind::Opaque {
                name: name.to_owned(),
                def: None,
            };
        };
        let layout = self
            .structs
            .get(struct_id.index())
            .map_or_else(Vec::new, |item| item.fields.clone());
        let mut lowered_fields = Vec::with_capacity(fields.len());
        for field in fields {
            let position = layout
                .iter()
                .position(|layout_field| layout_field.name == field.name);
            let Some(position) = position else {
                self.error(
                    "E0503",
                    format!("field `{}` was not found on struct `{name}`", field.name),
                    span,
                    "use a field declared in the struct",
                );
                let _ = self.lower_expr(&field.value);
                continue;
            };
            let index = u32::try_from(position).unwrap_or(u32::MAX);
            let value = self.lower_expr(&field.value);
            lowered_fields.push(HirFieldInit { index, value });
        }
        HirExprKind::Struct {
            struct_id,
            fields: lowered_fields,
        }
    }

    fn lower_match(&mut self, scrutinee: &Expr, arms: &[MatchArm]) -> HirExprKind {
        let scrutinee_ty = self.ty_of_expr(scrutinee);
        let scrutinee = Box::new(self.lower_expr(scrutinee));
        let mut lowered = Vec::with_capacity(arms.len());
        for arm in arms {
            self.push_env();
            let span = arm.body.span;
            let pattern = self.lower_pattern(&arm.pattern, &scrutinee_ty, span);
            let guard = arm.guard.as_ref().map(|guard| self.lower_expr(guard));
            let body = self.lower_expr(&arm.body);
            self.pop_env();
            lowered.push(HirArm {
                pattern,
                guard,
                body,
                span,
            });
        }
        HirExprKind::Match {
            scrutinee,
            arms: lowered,
        }
    }
}
