use bpc_parser::ast::{Expr, ExprKind, Pattern};

pub fn identifier_name(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Identifier(name) => name.clone(),
        ExprKind::Paren(inner) => identifier_name(inner),
        _ => String::new(),
    }
}

pub fn pattern_variant_name(pattern: &Pattern) -> Option<&str> {
    match pattern {
        Pattern::Variant { path, .. } | Pattern::Path(path) => path.last().map(String::as_str),
        _ => None,
    }
}

pub fn parse_int(text: &str) -> Option<i128> {
    text.replace('_', "").parse::<i128>().ok()
}

pub fn function_env(function: &bpc_parser::ast::FunctionItem) -> super::interval::Env {
    let mut env = std::collections::BTreeMap::new();
    for param in &function.params {
        if let Some(interval) = super::interval::interval_of_type(&param.ty) {
            env.insert(param.name.clone(), interval);
        } else if let bpc_parser::ast::TypeExpr::Named(name) = &param.ty
            && let Some(kind) = bpc_typecheck::IntKind::from_name(name)
        {
            env.insert(
                param.name.clone(),
                super::super::domain::Interval::from_type(&bpc_typecheck::Ty::Int(kind)),
            );
        }
    }
    env
}
