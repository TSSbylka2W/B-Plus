mod arena;
mod bit_interval;
mod calls;
mod calls_abort;
mod calls_meta;
mod calls_values;
mod capabilities;
mod capabilities_calls;
mod capabilities_effects;
mod capabilities_kind;
mod capabilities_needs;
mod capabilities_walk;
mod cond;
mod cond_guard;
mod cond_refine;
mod cond_util;
mod domain;
mod domain_types;
mod expr;
mod expr_cast;
mod expr_control;
mod expr_identifier;
mod expr_ops;
mod expr_ops_values;
mod expr_support;
mod extended;
mod float_domain;
#[cfg(test)]
mod float_domain_tests;
mod float_ops;
mod float_parse;
mod float_rules;
mod flow;
mod flow_let;
mod flow_loop;
mod flow_top;
mod function;
mod hard_style;
mod heap_budget;
mod helpers;
mod hot_path;
mod plan_helpers;
pub use hard_style::{
    check_hard_style, check_hard_style_syntax, check_hard_style_syntax_with_source,
    check_hard_style_with_source,
};
mod index;
mod lifecycle;
mod linearity;
mod linearity_taint;
mod linearity_usage;
mod lock_rank;
mod net_inflight;
mod net_rules;
mod net_wait;
mod place;
mod place_assign;
mod place_bounds;
mod place_compound;
mod place_return;
mod place_store;
mod plan;
mod providers;
mod providers_names;
mod ranges;
mod relations;
mod secret;
mod state;
mod state_join;
mod taint;
mod thread;
mod thread_data;
mod thread_data_scan;
mod thread_scan;
mod thread_scope;
mod totality;
mod totality_frame;
mod totality_walk;
mod traits;

use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{EntryItem, FireItem, ItemKind, Program};
use bpc_resolver::{DefId, Resolution};
use bpc_typecheck::{CheckedProgram, Ty};
use capabilities::{CapabilityInfo, analyze_capabilities};
use domain::{Interval, State};
use index::{Index, build_index, type_contains_ref};
use linearity::{LinearityInfo, analyze_linearity};
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub struct LoopFrame {
    pub breaks: Vec<State>,
    pub continues: Vec<State>,
    pub scope_base: usize,
}

pub fn rule_diagnostics_cached(
    program: &Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    file: &str,
    skipped: &BTreeSet<usize>,
) -> (
    Vec<Diagnostic>,
    HashSet<ByteSpan>,
    BTreeMap<usize, Vec<ByteSpan>>,
) {
    let mut rules = Rules::new(program, resolution, checked, file);
    rules.run(skipped);
    let proven = std::mem::take(&mut rules.proven_indices);
    let per_item = std::mem::take(&mut rules.item_proven);
    let mut errors = std::mem::take(&mut rules.errors);
    errors.extend(extended::extended_diagnostics(
        program, resolution, checked, file,
    ));
    (errors, proven, per_item)
}

pub struct Rules<'a> {
    pub program: &'a Program,
    pub resolution: &'a Resolution,
    pub checked: &'a CheckedProgram,
    pub file: String,
    pub errors: Vec<Diagnostic>,
    pub index: Index,
    pub linearity: LinearityInfo,
    pub capabilities: CapabilityInfo,
    pub reported: BTreeSet<(String, u32)>,
    pub loops: Vec<LoopFrame>,
    pub scopes: Vec<lifecycle::ScopeFrame>,
    pub return_ty: Ty,
    pub return_range: Option<Interval>,
    pub declared_ranges: BTreeMap<DefId, Interval>,
    pub global_ranges: BTreeMap<DefId, Interval>,
    pub thread: bool,
    pub generic: bool,
    pub total: bool,
    pub unchecked_seen: BTreeSet<DefId>,
    pub proven_indices: HashSet<ByteSpan>,
    pub item_proven: BTreeMap<usize, Vec<ByteSpan>>,
    pub current_item: Option<usize>,
    pub current_clauses: Vec<bpc_parser::ast::ContractClause>,
    pub current_params: Vec<(String, DefId)>,
}

impl<'a> Rules<'a> {
    fn new(
        program: &'a Program,
        resolution: &'a Resolution,
        checked: &'a CheckedProgram,
        file: &str,
    ) -> Self {
        let index = build_index(program, resolution);
        let linearity = analyze_linearity(program, resolution, &index);
        let capabilities = analyze_capabilities(program, &index);
        Self {
            program,
            resolution,
            checked,
            file: file.to_owned(),
            errors: Vec::new(),
            index,
            linearity,
            capabilities,
            reported: BTreeSet::new(),
            loops: Vec::new(),
            scopes: Vec::new(),
            return_ty: Ty::Void,
            return_range: None,
            declared_ranges: BTreeMap::new(),
            global_ranges: BTreeMap::new(),
            thread: false,
            generic: false,
            total: false,
            unchecked_seen: BTreeSet::new(),
            proven_indices: HashSet::new(),
            item_proven: BTreeMap::new(),
            current_item: None,
            current_clauses: Vec::new(),
            current_params: Vec::new(),
        }
    }

    pub(super) fn record_proven(&mut self, span: ByteSpan) {
        self.proven_indices.insert(span);
        if let Some(index) = self.current_item {
            self.item_proven.entry(index).or_default().push(span);
        }
    }

    pub(super) fn has_decreases(&self) -> bool {
        self.current_clauses
            .iter()
            .any(|clause| clause.kind == bpc_parser::ast::ContractKind::Decreases)
    }

    fn run(&mut self, skipped: &BTreeSet<usize>) {
        self.register_global_ranges();
        self.check_totality();
        self.check_arenas();
        self.check_capabilities();
        self.check_test_providers();
        self.check_traits();
        let program = self.program;
        for (index, item) in program.items().iter().enumerate() {
            self.current_item = None;
            match &item.kind {
                ItemKind::Struct(item_struct) => {
                    for field in &item_struct.fields {
                        if type_contains_ref(&field.ty) {
                            self.report(
                                "E0417",
                                "reference and slice fields are not allowed in structs".to_owned(),
                                field.span,
                                "store an owned value or a raw pointer instead",
                            );
                        }
                    }
                }
                ItemKind::Function(function) => {
                    if skipped.contains(&index) {
                        continue;
                    }
                    self.current_item = Some(index);
                    self.check_function(function, item.span);
                    self.current_item = None;
                }
                ItemKind::Entry(entry) => self.check_entry(entry),
                ItemKind::Global(statement) => self.analyze_global(statement),
                ItemKind::Fire(fire) => self.check_fire(fire),
                ItemKind::State(state) => self.check_state(state),
                ItemKind::Pipeline(pipeline) => {
                    self.check_pipeline_budget(pipeline, item.span);
                    self.check_pipeline(pipeline);
                }
                ItemKind::Enum(_)
                | ItemKind::Import(_)
                | ItemKind::Trait(_)
                | ItemKind::Impl(_) => {}
            }
        }
        self.errors
            .extend(plan::plan_diagnostics(self.program, &self.file));
    }

    fn check_entry(&mut self, entry: &EntryItem) {
        self.return_ty = Ty::Void;
        self.return_range = None;
        self.declared_ranges.clear();
        self.generic = false;
        self.total = false;
        self.thread = false;
        self.analyze_body(&entry.body);
    }

    fn check_fire(&mut self, fire: &FireItem) {
        let mut state = State::default();
        for arg in &fire.args {
            let value = self.eval_expr(arg, &mut state, false);
            self.consume_value(&value, &state, arg.span);
        }
    }
}
