use super::Lowerer;
use crate::expr::{HirExprKind, HirFieldInit};
use crate::stmt::HirArm;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, FieldInit, MatchArm};

impl Lowerer<'_> {
    pub(super) fn lower_struct_literal(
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

    pub(super) fn lower_match(&mut self, scrutinee: &Expr, arms: &[MatchArm]) -> HirExprKind {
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
