use super::{Binding, Context, Env, Expr, ExprKind, FunctionItem, TypeExpr};
use crate::ast::{BinaryOp, Literal, UnaryOp};

impl Context<'_> {
    pub(super) fn infer_type(&self, expr: &Expr, env: &Env) -> TypeExpr {
        match &expr.kind {
            ExprKind::Literal(Literal::Int(_) | Literal::Char(_)) => {
                TypeExpr::Named("i64".to_owned())
            }
            ExprKind::Literal(Literal::Float(_)) => TypeExpr::Named("f64".to_owned()),
            ExprKind::Literal(Literal::Bool(_)) => TypeExpr::Named("bool".to_owned()),
            ExprKind::Literal(Literal::String(_)) => TypeExpr::Named("string".to_owned()),
            ExprKind::Literal(Literal::Byte(_)) => TypeExpr::Named("u8".to_owned()),
            ExprKind::Identifier(name) => match super::lookup(env, name) {
                Some(Binding::Value(ty)) => ty,
                Some(Binding::Closure(_)) => TypeExpr::Named("i64".to_owned()),
                None => self
                    .closures
                    .get(name)
                    .map_or_else(|| TypeExpr::Named("i64".to_owned()), function_type),
            },
            ExprKind::Binary { op, left, .. } => match op {
                BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
                | BinaryOp::LogicalAnd
                | BinaryOp::LogicalOr => TypeExpr::Named("bool".to_owned()),
                _ => self.infer_type(left, env),
            },
            ExprKind::Unary { op, operand } => match op {
                UnaryOp::Not => TypeExpr::Named("bool".to_owned()),
                UnaryOp::Negate | UnaryOp::BitNot => self.infer_type(operand, env),
                _ => TypeExpr::Named("i64".to_owned()),
            },
            ExprKind::Call { callee, .. } => {
                if let ExprKind::Identifier(name) = &callee.kind {
                    if let Some(function) = self.closures.get(name) {
                        return function.return_type.clone();
                    }
                    if matches!(name.as_str(), "str_concat" | "i64_to_string" | "read_file") {
                        return TypeExpr::Named("string".to_owned());
                    }
                    if name == "print" || name == "print_bool" {
                        return TypeExpr::Named("void".to_owned());
                    }
                }
                TypeExpr::Named("i64".to_owned())
            }
            ExprKind::StructLiteral { name, .. } => TypeExpr::Named(name.clone()),
            ExprKind::Array(elements) => {
                let element = elements.first().map_or_else(
                    || TypeExpr::Named("i64".to_owned()),
                    |first| self.infer_type(first, env),
                );
                TypeExpr::Array {
                    length: Some(elements.len().to_string()),
                    element: Box::new(element),
                }
            }
            ExprKind::ArrayRepeat { element, count } => TypeExpr::Array {
                length: Some(count.to_string()),
                element: Box::new(self.infer_type(element, env)),
            },
            ExprKind::Paren(inner) | ExprKind::Try(inner) => self.infer_type(inner, env),
            ExprKind::Cast { target, .. } => target.clone(),
            _ => TypeExpr::Named("i64".to_owned()),
        }
    }
}

fn function_type(function: &FunctionItem) -> TypeExpr {
    TypeExpr::Function {
        params: function
            .params
            .iter()
            .map(|param| param.ty.clone())
            .collect(),
        ret: Box::new(function.return_type.clone()),
    }
}
