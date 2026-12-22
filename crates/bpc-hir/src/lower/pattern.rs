use super::literal::parse_integer;
use super::{Binding, Lowerer};
use crate::expr::HirLiteral;
use crate::ids::EnumId;
use crate::stmt::HirPattern;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Literal, Pattern};
use bpc_typecheck::Ty;

impl Lowerer<'_> {
    pub fn lower_pattern(
        &mut self,
        pattern: &Pattern,
        scrutinee_ty: &Ty,
        span: ByteSpan,
    ) -> HirPattern {
        match pattern {
            Pattern::Wildcard => HirPattern::Wildcard,
            Pattern::Identifier(name) => {
                let local = self.new_local(
                    name,
                    scrutinee_ty.clone(),
                    false,
                    1,
                    bpc_parser::QualifierFlags::default(),
                    span,
                );
                self.bind(name, Binding::Local(local));
                HirPattern::Binding(local)
            }
            Pattern::Literal(literal) => HirPattern::Literal(self.lower_literal(literal, span)),
            Pattern::Path(segments) => self.lower_pattern_path(segments, span),
            Pattern::Variant { path, fields } => self.lower_pattern_variant(path, fields, span),
        }
    }

    fn lower_pattern_variant(
        &mut self,
        path: &[String],
        fields: &[Pattern],
        span: ByteSpan,
    ) -> HirPattern {
        let Some(first) = path.first() else {
            return HirPattern::Wildcard;
        };
        let enum_id = self
            .resolution
            .lookup_from_root(first)
            .and_then(|def| self.enum_ids.get(&def).copied());
        let (Some(enum_id), Some(second)) = (enum_id, path.get(1)) else {
            return HirPattern::Wildcard;
        };
        let Some(variant) = self.enum_variant_index(enum_id, second) else {
            self.error(
                "E0504",
                format!("enum variant `{second}` was not found"),
                span,
                "use a variant declared in the enum",
            );
            return HirPattern::Wildcard;
        };
        let payload_types = self
            .enums
            .get(enum_id.index())
            .and_then(|item| item.variants.get(variant as usize))
            .map_or_else(Vec::new, |variant| variant.fields.clone());
        let lowered_fields = fields
            .iter()
            .enumerate()
            .map(|(index, field)| {
                let field_ty = payload_types.get(index).cloned().unwrap_or(Ty::Any);
                self.lower_pattern(field, &field_ty, span)
            })
            .collect();
        HirPattern::EnumVariantPayload {
            enum_id,
            variant,
            fields: lowered_fields,
        }
    }

    fn lower_pattern_path(&mut self, segments: &[String], span: ByteSpan) -> HirPattern {
        let Some(first) = segments.first() else {
            return HirPattern::Wildcard;
        };
        let enum_id = self
            .resolution
            .lookup_from_root(first)
            .and_then(|def| self.enum_ids.get(&def).copied());
        let (Some(enum_id), Some(second)) = (enum_id, segments.get(1)) else {
            return HirPattern::Wildcard;
        };
        self.enum_variant_index(enum_id, second).map_or_else(
            || {
                self.error(
                    "E0504",
                    format!("enum variant `{second}` was not found"),
                    span,
                    "use a variant declared in the enum",
                );
                HirPattern::Wildcard
            },
            |variant| HirPattern::EnumVariant { enum_id, variant },
        )
    }

    pub fn enum_variant_index(&self, enum_id: EnumId, name: &str) -> Option<u32> {
        let item = self.enums.get(enum_id.index())?;
        let position = item
            .variants
            .iter()
            .position(|variant| variant.name == name)?;
        u32::try_from(position).ok()
    }

    pub fn lower_literal(&mut self, literal: &Literal, span: ByteSpan) -> HirLiteral {
        match literal {
            Literal::Int(text) => parse_integer(text).map_or_else(
                || {
                    self.error(
                        "E0502",
                        format!("integer literal `{text}` cannot be parsed"),
                        span,
                        "use a decimal, hexadecimal, octal or binary integer literal",
                    );
                    HirLiteral::Int {
                        value: 0,
                        text: text.clone(),
                    }
                },
                |value| HirLiteral::Int {
                    value,
                    text: text.clone(),
                },
            ),
            Literal::Float(text) => HirLiteral::Float(text.clone()),
            Literal::String(text) => HirLiteral::String(text.clone()),
            Literal::Char(text) => HirLiteral::Char(text.clone()),
            Literal::Byte(text) => HirLiteral::Byte(text.clone()),
            Literal::ByteString(text) => HirLiteral::ByteString(text.clone()),
            Literal::Bool(value) => HirLiteral::Bool(*value),
            Literal::Null => HirLiteral::Null,
        }
    }
}
