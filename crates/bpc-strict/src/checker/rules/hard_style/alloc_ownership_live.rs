use super::super::extended::walk;
use super::{Context, push};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{Expr, ExprKind, Literal, UnaryOp};
use std::collections::{BTreeMap, BTreeSet};

const ALLOCATORS: [&str; 5] = [
    "mem_alloc",
    "mem_alloc_zeroed",
    "mem_alloc_aligned",
    "mem_realloc",
    "alloc",
];

#[derive(Default)]
pub(super) struct Live {
    pub(super) ids: BTreeMap<String, usize>,
    pub(super) origins: Vec<(String, ByteSpan)>,
    pub(super) reported: BTreeSet<usize>,
}

impl Live {
    pub(super) fn add(&mut self, name: String, origin_name: String, span: ByteSpan) -> usize {
        let id = self.origins.len();
        self.origins.push((origin_name, span));
        self.ids.insert(name, id);
        id
    }

    pub(super) fn alias(&mut self, name: String, target: &str) {
        if let Some(&id) = self.ids.get(target) {
            self.ids.insert(name, id);
        }
    }

    pub(super) fn remove_id(&mut self, id: usize) {
        self.ids.retain(|_, value| *value != id);
    }

    pub(super) fn free_mentions(&mut self, expr: &Expr) {
        let mut found = Vec::new();
        walk::visit_expr(expr, &mut |item| {
            if let ExprKind::Identifier(name) = &item.kind
                && let Some(&id) = self.ids.get(name)
            {
                found.push(id);
            }
        });
        for id in found {
            self.remove_id(id);
        }
    }

    fn live_origins(&self) -> BTreeSet<usize> {
        self.ids.values().copied().collect()
    }

    pub(super) fn merge(left: &Self, right: &Self) -> Self {
        let mut ids = BTreeMap::new();
        for (name, id) in &left.ids {
            ids.insert(name.clone(), *id);
        }
        for (name, id) in &right.ids {
            ids.insert(name.clone(), *id);
        }
        let origins = if left.origins.len() >= right.origins.len() {
            left.origins.clone()
        } else {
            right.origins.clone()
        };
        let mut reported = left.reported.clone();
        reported.extend(&right.reported);
        Self {
            ids,
            origins,
            reported,
        }
    }
}

pub(super) fn is_alloc_call(expr: &Expr) -> Option<String> {
    let ExprKind::Call { callee, .. } = &expr.kind else {
        return None;
    };
    match &callee.kind {
        ExprKind::Identifier(name) if ALLOCATORS.contains(&name.as_str()) => Some(name.clone()),
        _ => None,
    }
}

fn strip_alias(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name.as_str()),
        ExprKind::Paren(inner) | ExprKind::Cast { operand: inner, .. } => strip_alias(inner),
        ExprKind::Unary {
            op: UnaryOp::Reference | UnaryOp::MutableReference,
            operand,
        } => strip_alias(operand),
        _ => None,
    }
}

pub(super) fn alias_target(expr: &Expr, live: &Live) -> Option<String> {
    let name = strip_alias(expr)?;
    live.ids.contains_key(name).then(|| name.to_owned())
}

pub(super) fn transfers(expr: &Expr, live: &Live) -> Vec<usize> {
    match &expr.kind {
        ExprKind::Identifier(name) => live.ids.get(name).copied().into_iter().collect(),
        ExprKind::Paren(inner)
        | ExprKind::Cast { operand: inner, .. }
        | ExprKind::Unary {
            op: UnaryOp::Reference | UnaryOp::MutableReference,
            operand: inner,
        } => transfers(inner, live),
        ExprKind::StructLiteral { fields, .. } => {
            let mut found = Vec::new();
            for field in fields {
                found.extend(transfers(&field.value, live));
            }
            found
        }
        ExprKind::Call { callee, args } => {
            let name = match &callee.kind {
                ExprKind::Member { name, .. } | ExprKind::Identifier(name) => Some(name.as_str()),
                _ => None,
            };
            if matches!(name, Some("Some" | "Ok" | "option_ok")) {
                let mut found = Vec::new();
                for arg in args {
                    found.extend(transfers(arg, live));
                }
                found
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    }
}

pub(super) fn null_tested(expr: &Expr, live: &Live) -> Option<String> {
    let ExprKind::Binary { op, left, right } = &expr.kind else {
        return None;
    };
    if !matches!(op, bpc_parser::ast::BinaryOp::Equal) {
        return None;
    }
    let candidate = |side: &Expr, other: &Expr| -> Option<String> {
        let name = strip_alias(side)?;
        let is_null = match &other.kind {
            ExprKind::Literal(Literal::Int(text)) => text == "0",
            ExprKind::Literal(Literal::Null) => true,
            _ => false,
        };
        (is_null && live.ids.contains_key(name)).then(|| name.to_owned())
    };
    candidate(left, right).or_else(|| candidate(right, left))
}

pub(super) fn report_leaks(ctx: &Context<'_>, out: &mut Vec<Diagnostic>, live: &mut Live) {
    let active: BTreeSet<usize> = live.live_origins();
    for id in active {
        if live.reported.contains(&id) {
            continue;
        }
        live.reported.insert(id);
        let Some((name, span)) = live.origins.get(id).cloned() else {
            continue;
        };
        push(
            ctx,
            out,
            "E0576",
            format!(
                "local allocation `{name}` is not freed or ownership-transferred on every return path"
            ),
            span,
            "free it with `mem_free(...)` before every return (including early returns), or transfer ownership via `return`; `#[init_alloc]` functions are exempt",
        );
    }
}

impl Live {
    pub(super) fn clone_shallow(&self) -> Self {
        Self {
            ids: self.ids.clone(),
            origins: self.origins.clone(),
            reported: self.reported.clone(),
        }
    }
}
