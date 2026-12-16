use bpc_hir::{HirExpr, HirExprKind, HirLiteral, HirStmt, HirStmtKind};

pub fn property<'a>(statements: &'a [HirStmt], target: &str) -> Option<&'a HirExpr> {
    statements
        .iter()
        .find_map(|statement| match &statement.kind {
            HirStmtKind::PropertyAssign {
                target: name,
                value,
            } if name == target => Some(value),
            _ => None,
        })
}

pub fn opaque_name(expr: &HirExpr) -> Option<&str> {
    if let HirExprKind::Opaque { name, .. } = &expr.kind {
        Some(name.as_str())
    } else {
        None
    }
}

pub fn string_value(expr: &HirExpr) -> Option<String> {
    if let HirExprKind::Literal(HirLiteral::String(text)) = &expr.kind {
        let inner = text
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .unwrap_or(text);
        Some(inner.to_owned())
    } else {
        None
    }
}

pub fn int_value(expr: &HirExpr) -> Option<u128> {
    if let HirExprKind::Literal(HirLiteral::Int { value, .. }) = &expr.kind {
        Some(*value)
    } else {
        None
    }
}
