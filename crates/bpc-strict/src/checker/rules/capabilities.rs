use super::Rules;
use super::capabilities_effects::{Effects, function_effects};
use super::capabilities_needs::declared_capabilities;
use super::capabilities_walk::CapabilityScanner;
use super::index::Index;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{ItemKind, Program, StateMember, TypeExpr};
use bpc_resolver::DefId;
use std::collections::{BTreeMap, BTreeSet};

const MAX_CAPABILITY_ITERATIONS: usize = 32;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Capability {
    Net,
    NetRaw,
    NetLocal,
    Fs,
    Global,
    Ffi,
    Proc,
}

impl Capability {
    pub fn from_type_name(name: &str) -> Option<Self> {
        match name {
            "Net" => Some(Self::Net),
            "NetRaw" => Some(Self::NetRaw),
            "NetLocal" => Some(Self::NetLocal),
            "Fs" => Some(Self::Fs),
            "Global" => Some(Self::Global),
            "Ffi" => Some(Self::Ffi),
            "Proc" => Some(Self::Proc),
            _ => None,
        }
    }

    pub fn from_constructor(name: &str) -> Option<Self> {
        match name {
            "cap_net" => Some(Self::Net),
            "cap_net_raw" => Some(Self::NetRaw),
            "cap_net_local" => Some(Self::NetLocal),
            "cap_fs" => Some(Self::Fs),
            "cap_global" => Some(Self::Global),
            "cap_ffi" => Some(Self::Ffi),
            "cap_proc" => Some(Self::Proc),
            _ => None,
        }
    }

    pub fn from_effect(name: &str) -> Option<Self> {
        if name.starts_with("raw_net_") || name.starts_with("af_xdp_") || name.starts_with("rio_") {
            Some(Self::NetRaw)
        } else if name.starts_with("net_") || name.starts_with("io_uring_") {
            Some(Self::Net)
        } else if name.starts_with("file_")
            || matches!(
                name,
                "read_file" | "write_file" | "append_file" | "mmap_open" | "mmap_close"
            )
        {
            Some(Self::Fs)
        } else if matches!(name, "dll_open" | "dll_sym" | "c_call") {
            Some(Self::Ffi)
        } else if name.starts_with("proc_") || name == "exec_capture" {
            Some(Self::Proc)
        } else {
            None
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Net => "Net",
            Self::NetRaw => "NetRaw",
            Self::NetLocal => "NetLocal",
            Self::Fs => "Fs",
            Self::Global => "Global",
            Self::Ffi => "Ffi",
            Self::Proc => "Proc",
        }
    }

    pub const fn effect_label(self) -> &'static str {
        match self {
            Self::Net => "network operation",
            Self::NetRaw => "raw packet interception operation",
            Self::NetLocal => "local network operation",
            Self::Fs => "filesystem operation",
            Self::Global => "global state access",
            Self::Ffi => "FFI operation",
            Self::Proc => "process execution operation",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CapabilityInfo {
    required: BTreeMap<DefId, BTreeSet<Capability>>,
    function_params: BTreeMap<DefId, Vec<Option<Capability>>>,
}

impl CapabilityInfo {
    pub fn required_caps(&self, function: DefId) -> BTreeSet<Capability> {
        self.required.get(&function).cloned().unwrap_or_default()
    }

    pub fn param_cap(&self, function: DefId, position: usize) -> Option<Capability> {
        self.function_params
            .get(&function)
            .and_then(|params| params.get(position))
            .copied()
            .flatten()
    }
}

pub(super) struct CapabilityIssue {
    pub code: &'static str,
    pub message: String,
    pub span: ByteSpan,
    pub help: String,
}

impl CapabilityIssue {
    pub(super) fn new(code: &'static str, message: String, span: ByteSpan, help: &str) -> Self {
        Self {
            code,
            message,
            span,
            help: help.to_owned(),
        }
    }
}

pub fn capability_from_type(ty: &TypeExpr) -> Option<Capability> {
    match ty {
        TypeExpr::Named(name) => Capability::from_type_name(name),
        _ => None,
    }
}

struct FunctionCaps {
    id: DefId,
    params: Vec<Option<Capability>>,
    effects: Effects,
}

pub fn analyze_capabilities(program: &Program, index: &Index) -> CapabilityInfo {
    let mut functions = Vec::new();
    for item in program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        let Some(id) = index.function_ids.get(&function.name).copied() else {
            continue;
        };
        let params = function
            .params
            .iter()
            .map(|param| capability_from_type(&param.ty))
            .collect();
        let mut effects = function_effects(function, index);
        effects.caps.extend(declared_capabilities(function));
        functions.push(FunctionCaps {
            id,
            params,
            effects,
        });
    }
    let mut info = CapabilityInfo::default();
    for function in &functions {
        info.function_params
            .insert(function.id, function.params.clone());
        info.required
            .insert(function.id, function.effects.caps.clone());
    }
    for _ in 0..MAX_CAPABILITY_ITERATIONS {
        let mut changed = false;
        for function in &functions {
            let mut next = info.required.get(&function.id).cloned().unwrap_or_default();
            for callee in &function.effects.callees {
                let Some(caps) = info.required.get(callee) else {
                    continue;
                };
                let before = next.len();
                next.extend(caps.iter().copied());
                if next.len() != before {
                    changed = true;
                }
            }
            info.required.insert(function.id, next);
        }
        if !changed {
            break;
        }
    }
    info
}

impl Rules<'_> {
    pub(super) fn check_capabilities(&mut self) {
        let mut issues = Vec::new();
        self.scan_capability_items(&mut issues);
        for issue in issues {
            self.report(issue.code, issue.message, issue.span, &issue.help);
        }
    }

    fn scan_capability_items(&self, issues: &mut Vec<CapabilityIssue>) {
        for item in self.program.items() {
            match &item.kind {
                ItemKind::Function(function) => {
                    let trusted = function.name == "main"
                        || function.name.starts_with("__bplus_test_")
                        || function.attributes.iter().any(|attribute| {
                            attribute.name == "neuro" || attribute.name.starts_with("neuro_")
                        });
                    let function_id = self.index.function_ids.get(&function.name).copied();
                    let mut scanner = CapabilityScanner::for_function(
                        &self.index,
                        &self.capabilities,
                        issues,
                        function,
                        item.span,
                        function_id,
                        trusted,
                    );
                    scanner.scan_block(&function.body);
                }
                ItemKind::Entry(entry) => {
                    let mut scanner = self.root_scanner(issues);
                    scanner.scan_block(&entry.body);
                }
                ItemKind::Global(statement) => {
                    let mut scanner = self.root_scanner(issues);
                    scanner.scan_stmt(statement);
                }
                ItemKind::Fire(fire) => {
                    let mut scanner = self.root_scanner(issues);
                    for arg in &fire.args {
                        scanner.scan_expr(arg);
                    }
                }
                ItemKind::State(state) => self.scan_state_caps(state, issues),
                ItemKind::Pipeline(pipeline) => {
                    let mut scanner = self.root_scanner(issues);
                    for resource in &pipeline.resources {
                        for statement in &resource.statements {
                            scanner.scan_stmt(statement);
                        }
                    }
                    for pass in &pipeline.passes {
                        for statement in &pass.statements {
                            scanner.scan_stmt(statement);
                        }
                    }
                }
                ItemKind::Struct(_)
                | ItemKind::Enum(_)
                | ItemKind::Import(_)
                | ItemKind::Trait(_)
                | ItemKind::Impl(_) => {}
            }
        }
    }

    fn scan_state_caps(
        &self,
        state: &bpc_parser::ast::StateItem,
        issues: &mut Vec<CapabilityIssue>,
    ) {
        let mut scanner = self.root_scanner(issues);
        for member in &state.members {
            match member {
                StateMember::Var(statement) => scanner.scan_stmt(statement),
                StateMember::Entry(block) | StateMember::Exit(block) => {
                    scanner.scan_block(block);
                }
                StateMember::Transition(transition) => {
                    if let Some(guard) = &transition.guard {
                        scanner.scan_expr(guard);
                    }
                    if let Some(body) = &transition.body {
                        scanner.scan_block(body);
                    }
                }
            }
        }
    }

    fn root_scanner<'a>(&'a self, issues: &'a mut Vec<CapabilityIssue>) -> CapabilityScanner<'a> {
        CapabilityScanner::for_root(&self.index, &self.capabilities, issues)
    }
}
