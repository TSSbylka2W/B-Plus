use super::vector_names::is_builtin_type_name;
use super::{BUILTIN_TYPES, Resolver};
use crate::def::DefKind;
use crate::ids::DefId;
use crate::scope::ScopeKind;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, ExprKind, FieldInit, Pattern, SizeofOperand, TypeExpr};
use std::collections::BTreeSet;

impl Resolver<'_> {
    pub(super) fn resolve_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Literal(_) | ExprKind::Break | ExprKind::Continue => {}
            ExprKind::Identifier(name) => {
                if name != "Self" {
                    let _ = self.resolve_name(name, expr.span);
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.resolve_expr(left);
                self.resolve_expr(right);
            }
            ExprKind::Unary { operand, .. } => self.resolve_expr(operand),
            ExprKind::Call { callee, args } => {
                self.resolve_expr(callee);
                for arg in args {
                    self.resolve_expr(arg);
                }
            }
            ExprKind::Member { object, name } => self.resolve_member(object, name, expr.span),
            ExprKind::Index { object, index } => {
                self.resolve_expr(object);
                self.resolve_expr(index);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.resolve_expr(element);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => self.resolve_expr(element),
            ExprKind::Paren(inner) | ExprKind::Try(inner) => self.resolve_expr(inner),
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.resolve_expr(start);
                }
                if let Some(end) = end {
                    self.resolve_expr(end);
                }
            }
            ExprKind::Assign { target, value, .. } => {
                self.resolve_expr(target);
                self.resolve_expr(value);
            }
            ExprKind::Return(value) => {
                if let Some(value) = value {
                    self.resolve_expr(value);
                }
            }
            ExprKind::Cast { operand, target } => {
                self.resolve_expr(operand);
                self.resolve_type(target, expr.span);
            }
            ExprKind::Sizeof(operand) | ExprKind::Alignof(operand) => match operand {
                SizeofOperand::Type(target) => self.resolve_type(target, expr.span),
                SizeofOperand::Expr(inner) => self.resolve_expr(inner),
            },
            ExprKind::Block(block) => self.resolve_block(block),
            other => self.resolve_structured_expr(other, expr.span),
        }
    }

    fn resolve_structured_expr(&mut self, kind: &ExprKind, span: ByteSpan) {
        match kind {
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.resolve_expr(condition);
                self.resolve_block(then_branch);
                if let Some(branch) = else_branch {
                    self.resolve_expr(branch);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.resolve_expr(scrutinee);
                for arm in arms {
                    let previous = self.current_scope;
                    let scope =
                        self.create_scope(ScopeKind::Block, Some(previous), self.current_owner);
                    self.current_scope = scope;
                    self.resolve_pattern(&arm.pattern, arm.span);
                    if let Some(guard) = &arm.guard {
                        self.resolve_expr(guard);
                    }
                    self.resolve_expr(&arm.body);
                    self.current_scope = previous;
                }
            }
            ExprKind::StructLiteral { name, fields } => {
                self.resolve_struct_literal(name, fields, span);
            }
            _ => {}
        }
    }

    fn resolve_member(&mut self, object: &Expr, name: &str, span: ByteSpan) {
        self.resolve_expr(object);
        let ExprKind::Identifier(type_name) = &object.kind else {
            return;
        };
        if type_name == "Self" {
            return;
        }
        let Some(target) = self.lookup_in_scope(self.current_scope, type_name) else {
            return;
        };
        let is_enum = self
            .def(target)
            .is_some_and(|def| def.kind() == DefKind::EnumType);
        if is_enum {
            self.resolve_enum_member(target, name, span);
        }
    }

    fn resolve_enum_member(&mut self, enum_def: DefId, name: &str, span: ByteSpan) {
        let variant = self
            .defs
            .iter()
            .find(|def| {
                def.owner() == Some(enum_def)
                    && def.kind() == DefKind::EnumVariant
                    && def.name() == name
            })
            .map(crate::def::Def::id);
        if let Some(variant_id) = variant {
            self.record_reference(name, variant_id, span);
            return;
        }
        let enum_name = self
            .def(enum_def)
            .map_or_else(String::new, |def| def.name().to_owned());
        let message = format!("cannot find variant '{name}' in enum '{enum_name}'");
        self.error("E0101", message, span, "use a variant declared in the enum");
    }

    fn resolve_struct_literal(&mut self, name: &str, fields: &[FieldInit], span: ByteSpan) {
        let Some(def_id) = self.resolve_name(name, span) else {
            for field in fields {
                self.resolve_expr(&field.value);
            }
            return;
        };
        let is_struct = self
            .def(def_id)
            .is_some_and(|def| def.kind() == DefKind::StructType);
        if is_struct {
            self.check_struct_fields(def_id, name, fields, span);
        } else {
            self.error(
                "E0201",
                format!("expected struct type, found '{name}'"),
                span,
                "use the name of a declared struct",
            );
        }
        for field in fields {
            self.resolve_expr(&field.value);
        }
    }

    fn check_struct_fields(
        &mut self,
        def_id: DefId,
        name: &str,
        fields: &[FieldInit],
        span: ByteSpan,
    ) {
        let declared: BTreeSet<String> = self
            .defs
            .iter()
            .filter(|def| def.owner() == Some(def_id) && def.kind() == DefKind::Field)
            .map(|def| def.name().to_owned())
            .collect();
        let mut seen = BTreeSet::new();
        for field in fields {
            if !declared.contains(&field.name) {
                self.error(
                    "E0202",
                    format!("no field '{}' on type '{name}'", field.name),
                    span,
                    "use a field declared in the struct",
                );
            } else if !seen.insert(field.name.clone()) {
                self.error(
                    "E0102",
                    format!("field '{}' is initialized more than once", field.name),
                    span,
                    "remove the duplicate field initializer",
                );
            }
        }
    }

    fn resolve_pattern(&mut self, pattern: &Pattern, span: ByteSpan) {
        match pattern {
            Pattern::Wildcard | Pattern::Literal(_) => {}
            Pattern::Identifier(name) => {
                let _ = self.define(DefKind::Local, name, span, self.current_owner);
            }
            Pattern::Path(segments) => self.resolve_pattern_path(segments, span),
            Pattern::Variant { path, fields } => {
                self.resolve_pattern_path(path, span);
                for field in fields {
                    self.resolve_pattern(field, span);
                }
            }
        }
    }

    fn resolve_pattern_path(&mut self, segments: &[String], span: ByteSpan) {
        let Some(first) = segments.first() else {
            return;
        };
        let Some(target) = self.resolve_name(first, span) else {
            return;
        };
        let is_enum = self
            .def(target)
            .is_some_and(|def| def.kind() == DefKind::EnumType);
        if is_enum && let Some(second) = segments.get(1) {
            self.resolve_enum_member(target, second, span);
        }
    }

    pub(super) fn resolve_type(&mut self, ty: &TypeExpr, span: ByteSpan) {
        let stripped = bpc_parser::strip_qualifiers(ty);
        if &stripped != ty {
            self.resolve_type(&stripped, span);
            return;
        }
        match ty {
            TypeExpr::Named(name) => self.resolve_named_type(name, span),
            TypeExpr::Range { base, .. } => self.resolve_named_type(base, span),
            TypeExpr::Array { element, .. }
            | TypeExpr::Reference(element)
            | TypeExpr::MutableReference(element)
            | TypeExpr::Plastic(element)
            | TypeExpr::Pointer(element) => self.resolve_type(element, span),
            TypeExpr::Function { params, ret } => {
                for param in params {
                    self.resolve_type(param, span);
                }
                self.resolve_type(ret, span);
            }
        }
    }

    fn resolve_named_type(&mut self, name: &str, span: ByteSpan) {
        if BUILTIN_TYPES.contains(&name) || is_builtin_type_name(name) || name == "Self" {
            return;
        }
        let root = name.split("::").next().unwrap_or(name);
        let Some(target) = self.resolve_name(root, span) else {
            return;
        };
        let is_type = self.def(target).is_some_and(|def| def.kind().is_type());
        if !is_type {
            let found = self
                .def(target)
                .map_or("unknown", |def| def.kind().describe());
            let message = format!("expected type, found {found} '{root}'");
            self.error(
                "E0201",
                message,
                span,
                "use a struct, enum, state or built-in type",
            );
        }
    }

    fn resolve_name(&mut self, name: &str, span: ByteSpan) -> Option<DefId> {
        if let Some(target) = self.lookup_in_scope(self.current_scope, name) {
            self.record_reference(name, target, span);
            Some(target)
        } else {
            self.unknown_name_error(name, span);
            None
        }
    }
}
