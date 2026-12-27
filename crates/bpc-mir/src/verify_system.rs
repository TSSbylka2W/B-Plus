use crate::ir::{MirFunction, MirProgram};
use crate::verify::verify_program;
use crate::verify_cfg::{
    CfgIssue, CfgSummary, audit_cfg_program, check_cfg_preservation, summarize_cfg,
};
use crate::verify_dual::{
    EquivalenceMismatch, EquivalenceReport, audit_equivalence_program, check_equivalence,
    check_equivalence_with_reference,
};
use crate::verify_geometry::{
    GeometryIssue, GeometryReport, analyze_geometry_function, audit_geometry_program,
};
use crate::verify_resources::{
    AllocationInLoop, ResourceReport, allocation_free, analyze_resources_function,
    audit_resources_program, referenced_builtins,
};
use crate::verify_taint::{TaintReport, TaintSink, UseBeforeDef, audit_taint_program};
use crate::verify_xray::{XrayIssue, XrayReport, audit_xray_program, xray_function};
use bpc_hir::{BuiltinFunction, FunctionId};
use crate::opt_roofline::RooflineModel;
use std::collections::HashMap;

pub const AXES: [&str; 7] = [
    "structure",
    "xray",
    "taint",
    "geometry",
    "cfg",
    "dual",
    "resources",
];

#[derive(Clone, Debug, Default)]
pub struct SystemReport {
    pub structure: Vec<String>,
    pub xray: Vec<XrayIssue>,
    pub xray_reports: Vec<XrayReport>,
    pub taint: TaintReport,
    pub geometry: Vec<GeometryIssue>,
    pub geometry_reports: Vec<GeometryReport>,
    pub cfg: Vec<CfgIssue>,
    pub cfg_summaries: Vec<CfgSummary>,
    pub equivalence: Vec<EquivalenceReport>,
    pub resources: Vec<ResourceReport>,
    pub loop_allocations: Vec<AllocationInLoop>,
    pub builtins: Vec<FunctionId>,
}

impl SystemReport {
    pub fn compile_axes(&self) -> [bool; 7] {
        [
            self.structure.is_empty(),
            self.xray.is_empty() && self.xray_reports.iter().all(|item| item.issues.is_empty()),
            self.taint.uninitialized.is_empty() && self.taint.sinks.is_empty(),
            self.geometry.is_empty(),
            self.cfg.is_empty(),
            self.equivalence
                .iter()
                .all(|report| report.mismatches.is_empty()),
            self.loop_allocations.is_empty()
                && self.resources.iter().all(allocation_free),
        ]
    }

    pub fn failed_axes(&self) -> Vec<&'static str> {
        AXES.iter()
            .zip(self.compile_axes())
            .filter_map(|(name, ok)| if ok { None } else { Some(*name) })
            .collect()
    }

    pub fn is_clean(&self) -> bool {
        self.compile_axes().iter().all(|ok| *ok)
    }
}

pub fn audit_system(program: &MirProgram, file: &str) -> SystemReport {
    let structure = match verify_program(program, file) {
        Ok(()) => Vec::new(),
        Err(error) => error
            .into_diagnostics()
            .iter()
            .map(|item| item.message().to_owned())
            .collect(),
    };
    let xray_reports = program
        .functions
        .iter()
        .filter(|function| !function.secret)
        .map(xray_function)
        .collect();
    let geometry_reports = program
        .functions
        .iter()
        .filter(|function| !function.secret)
        .map(analyze_geometry_function)
        .collect();
    let cfg_summaries: Vec<CfgSummary> = program.functions.iter().map(summarize_cfg).collect();
    let resources = audit_resources_program(program);
    let loop_allocations = resources
        .iter()
        .flat_map(|report| report.issues.iter().cloned())
        .collect();
    let mut builtins: Vec<FunctionId> = referenced_builtins(program).into_iter().collect();
    builtins.sort();
    SystemReport {
        structure,
        xray: audit_xray_program(program),
        xray_reports,
        taint: audit_taint_program(program),
        geometry: audit_geometry_program(program),
        geometry_reports,
        cfg: audit_cfg_program(program),
        cfg_summaries,
        equivalence: Vec::new(),
        resources,
        loop_allocations,
        builtins,
    }
}

pub fn audit_optimization(before: &MirProgram, after: &MirProgram, file: &str) -> SystemReport {
    let mut report = audit_system(after, file);
    let mut cfg_mismatch = Vec::new();
    for source in &before.functions {
        if source.secret {
            continue;
        }
        if let Some(target) = after.functions.iter().find(|item| item.id == source.id) {
            cfg_mismatch.extend(check_cfg_preservation(source, target));
        }
    }
    report.cfg.extend(cfg_mismatch);
    report.equivalence = audit_equivalence_program(before, after);
    report
}

pub fn check_dual_equivalence(
    before: &MirFunction,
    after: &MirFunction,
    inputs: &[u64],
) -> EquivalenceReport {
    check_equivalence(before, after, inputs)
}

pub fn check_dual_reference(
    before: &MirFunction,
    after: &MirFunction,
    inputs: &[u64],
) -> EquivalenceReport {
    check_equivalence_with_reference(before, after, inputs)
}

pub fn first_mismatch(reports: &[EquivalenceReport]) -> Option<EquivalenceMismatch> {
    reports
        .iter()
        .flat_map(|report| report.mismatches.iter().cloned())
        .next()
}

pub fn taint_findings(report: &TaintReport) -> Vec<UseBeforeDef> {
    report.uninitialized.clone()
}

pub fn taint_sinks(report: &TaintReport) -> Vec<TaintSink> {
    report.sinks.clone()
}

pub fn builtin_names(program: &MirProgram) -> HashMap<FunctionId, BuiltinFunction> {
    program.builtins.iter().copied().collect()
}

pub fn resource_snapshot(
    program: &MirProgram,
    model: &RooflineModel,
) -> Vec<ResourceReport> {
    let builtins = builtin_names(program);
    program
        .functions
        .iter()
        .filter(|function| !function.secret)
        .map(|function| analyze_resources_function(function, &builtins, model))
        .collect()
}
