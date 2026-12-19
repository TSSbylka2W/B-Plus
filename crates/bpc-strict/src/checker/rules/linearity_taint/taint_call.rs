use super::super::index::Index;
use super::super::linearity::{LinearityInfo, ResourceOrigin, fresh_kind};
use super::expr_origins;
use bpc_parser::ast::{Expr, ExprKind};
use bpc_resolver::{DefId, DefKind};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn call_origins(
    callee: &Expr,
    args: &[Expr],
    index: &Index,
    info: &LinearityInfo,
    provenance: &BTreeMap<DefId, BTreeSet<ResourceOrigin>>,
) -> BTreeSet<ResourceOrigin> {
    let ExprKind::Identifier(name) = &callee.kind else {
        return BTreeSet::new();
    };
    let Some(id) = index.ref_at(callee.span) else {
        return BTreeSet::new();
    };
    match index.def_kind(id) {
        Some(DefKind::BuiltinFunction) => {
            let mut origins = BTreeSet::new();
            if fresh_kind(name).is_some() {
                origins.insert(ResourceOrigin::Fresh);
            }
            origins
        }
        Some(DefKind::Function) => {
            let mut origins = BTreeSet::new();
            if info.returns_fresh(id) {
                origins.insert(ResourceOrigin::Fresh);
            }
            for (position, arg) in args.iter().enumerate() {
                if info.returns_param(id, position) {
                    origins.extend(expr_origins(arg, index, info, provenance));
                }
            }
            origins
        }
        _ => BTreeSet::new(),
    }
}
