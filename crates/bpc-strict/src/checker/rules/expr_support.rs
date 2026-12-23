use super::Rules;
use super::domain::Interval;
use super::expr::Value;
use super::float_domain::FloatInterval;
use super::float_parse::{literal_is_f32, parse_literal};
use super::index::{resolve_named, resolve_type_expr};
use bpc_parser::ast::{Expr, ExprKind, Literal, SizeofOperand};
use bpc_typecheck::Ty;

impl Rules<'_> {
    #[allow(clippy::cast_possible_truncation)]
    pub(super) fn eval_literal(&mut self, expr: &Expr, literal: &Literal) -> Value {
        match literal {
            Literal::Int(text) => {
                let parsed = crate::literal::parse_integer(text)
                    .and_then(|value| i128::try_from(value).ok());
                let interval = parsed.map_or_else(
                    || Interval::from_type(&self.expr_ty(expr)),
                    Interval::constant,
                );
                Value::int(interval)
            }
            Literal::Float(text) => self.eval_float_literal(expr, text),
            Literal::Bool(value) => Value {
                truth: Some(*value),
                ..Value::plain()
            },
            _ => Value::plain(),
        }
    }

    fn eval_float_literal(&mut self, expr: &Expr, text: &str) -> Value {
        let wide = parse_literal(text);
        let ty = self.expr_ty(expr);
        let narrow = literal_is_f32(text) || matches!(ty, Ty::F32);
        let value = match wide {
            Some(raw) if narrow => f64::from(raw as f32),
            Some(raw) => raw,
            None => {
                self.report(
                    "E0468",
                    format!("invalid float literal `{text}`"),
                    expr.span,
                    "use a finite decimal or exponent float literal",
                );
                return Value {
                    float_interval: Some(FloatInterval::unknown()),
                    ..Value::plain()
                };
            }
        };
        if !value.is_finite() {
            self.report(
                "E0468",
                format!("float literal `{text}` is not finite"),
                expr.span,
                "use a finite literal that fits the target float type",
            );
        }
        Value {
            float_interval: Some(FloatInterval::from_f64(value)),
            ..Value::plain()
        }
    }

    pub(super) fn eval_sizeof(&self, operand: &SizeofOperand) -> Value {
        let ty = match operand {
            SizeofOperand::Type(target) => resolve_type_expr(target, self.resolution),
            SizeofOperand::Expr(inner) => {
                if let ExprKind::Identifier(name) = &inner.kind
                    && self.index.ref_at(inner.span).is_none()
                {
                    resolve_named(name, self.resolution)
                } else {
                    self.expr_ty(inner)
                }
            }
        };
        let size = self.checked.layouts().size_of(&ty);
        Value::int(Interval::constant(i128::from(size)))
    }
}
