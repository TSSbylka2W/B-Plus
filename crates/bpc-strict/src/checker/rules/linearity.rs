use super::domain::ResourceKind;
use super::index::Index;
use super::linearity_taint::taint_fixpoint;
use super::linearity_usage::{ReturnUsage, scan_block_usage};
use bpc_parser::ast::{FunctionItem, ItemKind, Program, TypeExpr};
use bpc_resolver::{DefId, DefKind, Resolution};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const MAX_LINEARITY_ITERATIONS: usize = 32;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ResourceOrigin {
    Param(DefId),
    Fresh,
}

#[derive(Clone, Debug, Default)]
pub struct LinearityInfo {
    pub param_ids: BTreeMap<DefId, Vec<DefId>>,
    pub resource_params: BTreeMap<DefId, Vec<bool>>,
    pub returns_fresh: BTreeSet<DefId>,
    pub return_params: BTreeMap<DefId, BTreeSet<usize>>,
}

impl LinearityInfo {
    pub fn consumes_resource(&self, function: DefId, index: usize) -> bool {
        self.resource_params
            .get(&function)
            .and_then(|flags| flags.get(index))
            .copied()
            .unwrap_or(false)
    }

    pub fn accepts_resource(&self, function: DefId, index: usize) -> bool {
        self.consumes_resource(function, index) || self.returns_param(function, index)
    }

    pub fn returns_fresh(&self, function: DefId) -> bool {
        self.returns_fresh.contains(&function)
    }

    pub fn returns_param(&self, function: DefId, position: usize) -> bool {
        self.return_params
            .get(&function)
            .is_some_and(|positions| positions.contains(&position))
    }
}

pub fn fresh_kind(name: &str) -> Option<ResourceKind> {
    match name {
        "mem_alloc" | "mem_alloc_zeroed" => Some(ResourceKind::Memory),
        "thread_spawn" => Some(ResourceKind::Task),
        "file_open" => Some(ResourceKind::File),
        "net_tcp_listen"
        | "net_tcp_accept"
        | "net_tcp_connect"
        | "net_tcp_connect_timeout"
        | "net_udp_bind"
        | "net_iocp_create"
        | "io_uring_create"
        | "af_xdp_open"
        | "rio_open"
        | "raw_net_open" => Some(ResourceKind::Socket),
        _ => None,
    }
}

pub fn is_release_builtin(name: &str) -> bool {
    matches!(
        name,
        "file_close"
            | "net_close"
            | "raw_net_close"
            | "af_xdp_close"
            | "rio_close"
            | "io_uring_close"
            | "mem_free"
            | "mem_free_secret"
            | "thread_join"
    )
}

struct FunctionInfo<'a> {
    id: DefId,
    function: &'a FunctionItem,
}

pub fn analyze_linearity(
    program: &Program,
    _resolution: &Resolution,
    index: &Index,
) -> LinearityInfo {
    let mut info = LinearityInfo::default();
    let mut functions = Vec::new();
    for item in program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        let Some(id) = index.function_ids.get(&function.name).copied() else {
            continue;
        };
        let mut param_ids = Vec::new();
        for param in &function.params {
            if let Some(param_id) = index.local_at(item.span, &param.name) {
                param_ids.push(param_id);
            }
        }
        let flags = vec![false; param_ids.len()];
        info.param_ids.insert(id, param_ids);
        info.resource_params.insert(id, flags);
        functions.push(FunctionInfo { id, function });
    }
    for _ in 0..MAX_LINEARITY_ITERATIONS {
        let before_params = info.resource_params.clone();
        let before_fresh = info.returns_fresh.clone();
        let before_return_params = info.return_params.clone();
        for function in &functions {
            analyze_function(function, index, &mut info);
        }
        if info.resource_params == before_params
            && info.returns_fresh == before_fresh
            && info.return_params == before_return_params
        {
            break;
        }
    }
    info
}

fn analyze_function(function: &FunctionInfo<'_>, index: &Index, info: &mut LinearityInfo) {
    let Some(param_ids) = info.param_ids.get(&function.id).cloned() else {
        return;
    };
    let provenance = taint_fixpoint(function.function, &param_ids, index, info);
    let mut returns = ReturnUsage::default();
    let mut consumed = BTreeSet::new();
    scan_block_usage(
        &function.function.body,
        index,
        info,
        &provenance,
        &mut returns,
        &mut consumed,
    );
    if returns.fresh {
        info.returns_fresh.insert(function.id);
    }
    let mut returned_positions = BTreeSet::new();
    for (position, param_id) in param_ids.iter().enumerate() {
        if returns.params.contains(param_id) {
            returned_positions.insert(position);
        }
    }
    info.return_params.insert(function.id, returned_positions);
    if let Some(flags) = info.resource_params.get_mut(&function.id) {
        for (position, param_id) in param_ids.iter().enumerate() {
            if consumed.contains(param_id)
                && let Some(flag) = flags.get_mut(position)
            {
                *flag = true;
            }
        }
    }
}

pub(super) fn is_local_or_param(kind: Option<DefKind>) -> bool {
    matches!(kind, Some(DefKind::Local | DefKind::Parameter))
}

pub(super) fn is_escaping_cast(target: &TypeExpr) -> bool {
    match target {
        TypeExpr::Pointer(_) => true,
        TypeExpr::Named(name) => name == "string",
        _ => false,
    }
}
