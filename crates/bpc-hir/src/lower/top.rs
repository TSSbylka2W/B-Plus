use super::{Binding, Lowerer};
use crate::ids::{GlobalId, StateId};
use crate::module::{HirEntry, HirFire, HirState, HirStateTarget, HirTransition};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{ItemKind, StateItem, StateMember, StmtKind, Transition};
use bpc_resolver::DefKind;
use bpc_typecheck::Ty;

impl Lowerer<'_> {
    pub fn predeclare_states(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::State(state_item) = &item.kind else {
                continue;
            };
            let Some(def) = self.resolution.lookup_from_root(&state_item.name) else {
                self.error(
                    "E0501",
                    format!("state `{}` has no resolved declaration", state_item.name),
                    item.span,
                    "declare the state at module scope",
                );
                continue;
            };
            let id = StateId::new(self.states.len());
            self.state_ids.insert(def, id);
            self.states.push(HirState {
                id,
                def,
                name: state_item.name.clone(),
                variables: Vec::new(),
                entries: Vec::new(),
                exits: Vec::new(),
                transitions: Vec::new(),
                locals: Vec::new(),
                span: item.span,
            });
            let mut variables = Vec::new();
            for member in &state_item.members {
                let StateMember::Var(statement) = member else {
                    continue;
                };
                let StmtKind::Let(let_stmt) = &statement.kind else {
                    continue;
                };
                let var_def = self
                    .resolution
                    .defs()
                    .iter()
                    .find(|candidate| {
                        candidate.owner() == Some(def)
                            && candidate.kind() == DefKind::StateVariable
                            && candidate.name() == let_stmt.name
                    })
                    .map(bpc_resolver::Def::id);
                let Some(var_def) = var_def else {
                    self.error(
                        "E0501",
                        format!(
                            "state variable `{}` has no resolved declaration",
                            let_stmt.name
                        ),
                        statement.span,
                        "declare the variable inside the state",
                    );
                    continue;
                };
                let ty = let_stmt.ty.as_ref().map_or_else(
                    || {
                        let_stmt
                            .init
                            .as_ref()
                            .map_or(Ty::Any, |init| self.ty_of_expr(init))
                    },
                    |annotation| self.resolve_type(annotation),
                );
                let global = self.push_global(
                    var_def,
                    let_stmt.name.clone(),
                    ty,
                    let_stmt.mutable,
                    statement.span,
                );
                variables.push(global);
            }
            if let Some(slot) = self.states.get_mut(id.index()) {
                slot.variables = variables;
            }
        }
    }

    pub fn lower_states(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::State(state_item) = &item.kind else {
                continue;
            };
            let Some(def) = self.resolution.lookup_from_root(&state_item.name) else {
                continue;
            };
            let Some(state_id) = self.state_ids.get(&def).copied() else {
                continue;
            };
            let variable_ids = self
                .states
                .get(state_id.index())
                .map_or_else(Vec::new, |state| state.variables.clone());
            self.reset_locals();
            self.push_env();
            self.bind_state_variables(&variable_ids);
            self.lower_state_variables(state_item, &variable_ids);
            self.lower_state_members(state_item, state_id, item.span);
            let locals = std::mem::take(&mut self.locals);
            if let Some(slot) = self.states.get_mut(state_id.index()) {
                slot.locals = locals;
            }
            self.pop_env();
            self.env.clear();
        }
    }

    fn bind_state_variables(&mut self, variable_ids: &[GlobalId]) {
        let mut names = Vec::with_capacity(variable_ids.len());
        for id in variable_ids {
            let name = self
                .globals
                .get(id.index())
                .map(|global| global.name.clone());
            if let Some(name) = name {
                names.push((name, *id));
            }
        }
        for (name, id) in names {
            self.bind(&name, Binding::Global(id));
        }
    }

    fn lower_state_variables(&mut self, state_item: &StateItem, variable_ids: &[GlobalId]) {
        let mut cursor = 0_usize;
        for member in &state_item.members {
            let StateMember::Var(statement) = member else {
                continue;
            };
            let StmtKind::Let(let_stmt) = &statement.kind else {
                continue;
            };
            if let Some(id) = variable_ids.get(cursor).copied() {
                let init = let_stmt.init.as_ref().map(|init| self.lower_expr(init));
                if let Some(slot) = self.globals.get_mut(id.index()) {
                    slot.init = init;
                }
            }
            cursor += 1;
        }
    }

    fn lower_state_members(&mut self, state_item: &StateItem, state_id: StateId, span: ByteSpan) {
        for member in &state_item.members {
            match member {
                StateMember::Var(_) => {}
                StateMember::Entry(block) => {
                    let lowered = self.lower_block(block);
                    if let Some(slot) = self.states.get_mut(state_id.index()) {
                        slot.entries.push(lowered);
                    }
                }
                StateMember::Exit(block) => {
                    let lowered = self.lower_block(block);
                    if let Some(slot) = self.states.get_mut(state_id.index()) {
                        slot.exits.push(lowered);
                    }
                }
                StateMember::Transition(transition) => {
                    let lowered = self.lower_transition(transition, span);
                    if let Some(slot) = self.states.get_mut(state_id.index()) {
                        slot.transitions.push(lowered);
                    }
                }
            }
        }
    }

    fn lower_transition(
        &mut self,
        transition: &Transition,
        fallback_span: ByteSpan,
    ) -> HirTransition {
        let timeout = transition
            .timeout
            .as_ref()
            .map(|timeout| self.lower_expr(timeout));
        let guard = transition
            .guard
            .as_ref()
            .map(|guard| self.lower_expr(guard));
        let body = transition.body.as_ref().map(|body| self.lower_block(body));
        let target = if transition.target == "Self" {
            HirStateTarget::SelfState
        } else {
            let resolved = self
                .resolution
                .lookup_from_root(&transition.target)
                .and_then(|def| self.state_ids.get(&def).copied());
            resolved.map_or_else(
                || {
                    self.error(
                        "E0501",
                        format!("transition target `{}` was not resolved", transition.target),
                        fallback_span,
                        "use a declared state name or Self",
                    );
                    HirStateTarget::SelfState
                },
                HirStateTarget::State,
            )
        };
        let event_def = if transition.event == "always" || transition.timeout.is_some() {
            None
        } else {
            self.resolution.lookup_from_root(&transition.event)
        };
        let span = transition
            .body
            .as_ref()
            .map_or(fallback_span, |body| body.span);
        HirTransition {
            event: transition.event.clone(),
            event_def,
            timeout,
            guard,
            target,
            body,
            span,
        }
    }

    pub fn lower_entries(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::Entry(entry) = &item.kind else {
                continue;
            };
            let Some(def) = self.resolution.lookup_from_root(&entry.name) else {
                self.error(
                    "E0501",
                    format!("entry `{}` has no resolved declaration", entry.name),
                    item.span,
                    "declare the entry at module scope",
                );
                continue;
            };
            self.reset_locals();
            let body = self.lower_block(&entry.body);
            let locals = std::mem::take(&mut self.locals);
            self.entries.push(HirEntry {
                def,
                name: entry.name.clone(),
                body,
                locals,
                span: item.span,
            });
        }
        self.env.clear();
    }

    pub fn lower_fires(&mut self) {
        let program = self.program;
        for item in program.items() {
            let ItemKind::Fire(fire) = &item.kind else {
                continue;
            };
            self.reset_locals();
            let args = fire.args.iter().map(|arg| self.lower_expr(arg)).collect();
            let locals = std::mem::take(&mut self.locals);
            let event_def = self.resolution.lookup_from_root(&fire.event);
            self.fires.push(HirFire {
                event: fire.event.clone(),
                event_def,
                args,
                locals,
                span: item.span,
            });
        }
        self.env.clear();
    }
}
