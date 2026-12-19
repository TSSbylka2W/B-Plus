use super::Rules;
use super::domain::Interval;
use super::expr::Value;
use super::index::{resolve_named, resolve_type_expr};
use bpc_parser::ast::{Expr, ExprKind, Literal, SizeofOperand};

impl Rules<'_> {
    pub(super) fn eval_literal(&self, expr: &Expr, literal: &Literal) -> Value {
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
            Literal::Bool(value) => Value {
                truth: Some(*value),
                ..Value::plain()
            },
            _ => Value::plain(),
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
