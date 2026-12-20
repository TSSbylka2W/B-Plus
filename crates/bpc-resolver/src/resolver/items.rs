use super::{BUILTIN_EVENT, Resolver, ZERO_SPAN};
use crate::def::DefKind;
use crate::ids::DefId;
use crate::scope::ScopeKind;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{
    AssignOp, EntryItem, Expr, ExprKind, FireItem, FunctionItem, Item, ItemKind, PipelineItem,
    StateItem, StateMember, Stmt, StmtKind, StructItem, Transition,
};
use std::collections::BTreeMap;

const PIPELINE_FUNCTIONS: &[&str] = &["dispatch"];
const PIPELINE_VALUES: &[&str] = &[
    "input",
    "transient",
    "output",
    "texture",
    "texture2d",
    "rwtexture",
    "rwtexture2d",
    "structured",
    "rwstructured",
];

impl Resolver<'_> {
    pub(super) fn predeclare_events(&mut self) {
        let program = self.program;
        let mut events: BTreeMap<String, ByteSpan> = BTreeMap::new();
        events.insert(BUILTIN_EVENT.to_owned(), ZERO_SPAN);
        for item in program.items() {
            let ItemKind::State(state) = &item.kind else {
                continue;
            };
            for member in &state.members {
                if let StateMember::Transition(transition) = member
                    && transition.event != "always"
                    && transition.timeout.is_none()
                {
                    events.entry(transition.event.clone()).or_insert(item.span);
                }
            }
        }
        for (name, span) in events {
            if let Some(existing) = self.lookup_in_scope(self.root_scope, &name) {
                if self
                    .def(existing)
                    .is_some_and(|def| def.kind() == DefKind::Event)
                {
                    continue;
                }
                self.duplicate_error(&name, DefKind::Event, span);
                continue;
            }
            let id = self.add_def(DefKind::Event, &name, span, None);
            self.insert_in_scope(self.root_scope, &name, id);
        }
    }

    pub(super) fn resolve_items(&mut self) {
        let program = self.program;
        for (index, item) in program.items().iter().enumerate() {
            let def_id = self.item_defs.get(index).copied().flatten();
            self.resolve_item(item, def_id);
        }
    }

    fn resolve_item(&mut self, item: &Item, def_id: Option<DefId>) {
        match &item.kind {
            ItemKind::Function(function) => {
                if let Some(id) = def_id {
                    self.resolve_function(function, id, item.span);
                }
            }
            ItemKind::Struct(item_struct) => self.resolve_struct(item_struct, item.span),
            ItemKind::Enum(item_enum) => {
                for variant in &item_enum.variants {
                    for field in &variant.fields {
                        self.resolve_type(field, item.span);
                    }
                }
            }
            ItemKind::Import(_) | ItemKind::Trait(_) | ItemKind::Impl(_) => {}
            ItemKind::State(state) => {
                if let Some(id) = def_id {
                    self.resolve_state(state, id, item.span);
                }
            }
            ItemKind::Entry(entry) => {
                if let Some(id) = def_id {
                    self.resolve_entry(entry, id);
                }
            }
            ItemKind::Fire(fire) => self.resolve_fire(fire, item.span),
            ItemKind::Pipeline(pipeline) => {
                if let Some(id) = def_id {
                    self.resolve_pipeline(pipeline, id, item.span);
                }
            }
            ItemKind::Global(statement) => self.resolve_global(statement),
        }
    }

    fn resolve_function(&mut self, function: &FunctionItem, def_id: DefId, span: ByteSpan) {
        for param in &function.params {
            self.resolve_type(&param.ty, span);
        }
        self.resolve_type(&function.return_type, span);
        let previous_scope = self.current_scope;
        let previous_owner = self.current_owner;
        let scope = self.create_scope(ScopeKind::Function, Some(previous_scope), Some(def_id));
        self.current_scope = scope;
        self.current_owner = Some(def_id);
        for param in &function.params {
            let _ = self.define(DefKind::Parameter, &param.name, span, Some(def_id));
        }
        self.resolve_block(&function.body);
        self.current_scope = previous_scope;
        self.current_owner = previous_owner;
    }

    fn resolve_struct(&mut self, item: &StructItem, span: ByteSpan) {
        for field in &item.fields {
            self.resolve_type(&field.ty, span);
        }
    }

    fn resolve_state(&mut self, state: &StateItem, def_id: DefId, span: ByteSpan) {
        let previous_scope = self.current_scope;
        let previous_owner = self.current_owner;
        let scope = self.create_scope(ScopeKind::State, Some(previous_scope), Some(def_id));
        self.current_scope = scope;
        self.current_owner = Some(def_id);
        for member in &state.members {
            if let StateMember::Var(statement) = member
                && let StmtKind::Let(let_stmt) = &statement.kind
            {
                let _ = self.define(
                    DefKind::StateVariable,
                    &let_stmt.name,
                    statement.span,
                    Some(def_id),
                );
            }
        }
        for member in &state.members {
            match member {
                StateMember::Var(statement) => self.resolve_state_var(statement),
                StateMember::Entry(block) | StateMember::Exit(block) => self.resolve_block(block),
                StateMember::Transition(transition) => self.resolve_transition(transition, span),
            }
        }
        self.current_scope = previous_scope;
        self.current_owner = previous_owner;
    }

    fn resolve_state_var(&mut self, statement: &Stmt) {
        if let StmtKind::Let(let_stmt) = &statement.kind {
            self.resolve_let_initializers(let_stmt, statement.span);
        }
    }

    fn resolve_transition(&mut self, transition: &Transition, span: ByteSpan) {
        if transition.event != "always"
            && transition.timeout.is_none()
            && let Some(target) = self.lookup_in_scope(self.root_scope, &transition.event)
        {
            self.record_reference(&transition.event, target, span);
        } else if transition.event != "always" && transition.timeout.is_none() {
            self.unknown_name_error(&transition.event, span);
        }
        if let Some(timeout) = &transition.timeout {
            self.resolve_expr(timeout);
        }
        if transition.target != "Self" {
            if let Some(target) = self.lookup_in_scope(self.root_scope, &transition.target) {
                let is_state = self
                    .def(target)
                    .is_some_and(|def| def.kind() == DefKind::StateType);
                if is_state {
                    self.record_reference(&transition.target, target, span);
                } else {
                    let message =
                        format!("transition target '{}' is not a state", transition.target);
                    self.error("E0201", message, span, "use a declared state name or Self");
                }
            } else {
                self.unknown_name_error(&transition.target, span);
            }
        }
        if let Some(guard) = &transition.guard {
            self.resolve_expr(guard);
        }
        if let Some(body) = &transition.body {
            self.resolve_block(body);
        }
    }

    fn resolve_entry(&mut self, entry: &EntryItem, def_id: DefId) {
        let previous_scope = self.current_scope;
        let previous_owner = self.current_owner;
        let scope = self.create_scope(ScopeKind::Function, Some(previous_scope), Some(def_id));
        self.current_scope = scope;
        self.current_owner = Some(def_id);
        self.resolve_block(&entry.body);
        self.current_scope = previous_scope;
        self.current_owner = previous_owner;
    }

    fn resolve_fire(&mut self, fire: &FireItem, span: ByteSpan) {
        for arg in &fire.args {
            self.resolve_expr(arg);
        }
        if let Some(target) = self.lookup_in_scope(self.root_scope, &fire.event) {
            self.record_reference(&fire.event, target, span);
        } else {
            self.unknown_name_error(&fire.event, span);
        }
    }

    fn resolve_pipeline(&mut self, pipeline: &PipelineItem, def_id: DefId, span: ByteSpan) {
        let previous_scope = self.current_scope;
        let previous_owner = self.current_owner;
        let scope = self.create_scope(ScopeKind::Pipeline, Some(previous_scope), Some(def_id));
        self.current_scope = scope;
        self.current_owner = Some(def_id);
        for name in PIPELINE_FUNCTIONS {
            let id = self.add_def(DefKind::BuiltinFunction, name, span, Some(def_id));
            self.insert_current(name, id);
        }
        for name in PIPELINE_VALUES {
            let id = self.add_def(DefKind::PipelineSymbol, name, span, Some(def_id));
            self.insert_current(name, id);
        }
        for resource in &pipeline.resources {
            let _ = self.define(
                DefKind::PipelineResource,
                &resource.name,
                span,
                Some(def_id),
            );
        }
        for pass in &pipeline.passes {
            let _ = self.define(DefKind::PipelinePass, &pass.name, span, Some(def_id));
        }
        for resource in &pipeline.resources {
            self.resolve_pipeline_statements(&resource.statements);
        }
        for pass in &pipeline.passes {
            self.resolve_pipeline_statements(&pass.statements);
        }
        self.current_scope = previous_scope;
        self.current_owner = previous_owner;
    }

    fn resolve_pipeline_statements(&mut self, statements: &[Stmt]) {
        for statement in statements {
            if let Some((target, value)) = pipeline_property_value(statement) {
                if (target == "type" || target == "element")
                    && let ExprKind::Identifier(name) = &value.kind
                    && self.lookup_in_scope(self.current_scope, name).is_none()
                {
                    continue;
                }
                self.resolve_expr(value);
            } else {
                self.resolve_stmt(statement);
            }
        }
    }

    fn resolve_global(&mut self, statement: &Stmt) {
        if let StmtKind::Let(let_stmt) = &statement.kind {
            self.resolve_let_initializers(let_stmt, statement.span);
        }
    }
}

fn pipeline_property_value(statement: &Stmt) -> Option<(&str, &Expr)> {
    let StmtKind::Expr(expr) = &statement.kind else {
        return None;
    };
    let ExprKind::Assign { target, op, value } = &expr.kind else {
        return None;
    };
    if *op != AssignOp::Assign {
        return None;
    }
    let ExprKind::Identifier(name) = &target.kind else {
        return None;
    };
    Some((name.as_str(), value))
}
