mod body;
mod builtins;
mod expr;
mod items;
mod vector_names;

use crate::def::{Def, DefKind};
use crate::error::ResolveError;
use crate::ids::{DefId, ScopeId};
use crate::resolution::{Reference, Resolution};
use crate::scope::{Scope, ScopeKind};
use builtins::BUILTIN_FUNCTIONS;

pub const BUILTIN_EVENT: &str = "stdin";
pub const ZERO_SPAN: ByteSpan = ByteSpan::saturating_new(0, 0);
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use bpc_parser::ast::{ItemKind, Program, StmtKind};

const BUILTIN_TYPES: &[&str] = &[
    "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "be_u16", "be_u32", "be_u64", "f32",
    "f64", "bool", "string", "void", "any", "Net", "NetRaw", "NetLocal", "Fs", "Global", "Ffi",
    "Proc",
];

pub fn resolve_program(program: &Program, file: &str) -> Result<Resolution, ResolveError> {
    let mut resolver = Resolver::new(program, file);
    resolver.run();
    resolver.finish()
}

struct Resolver<'a> {
    file: String,
    program: &'a Program,
    item_defs: Vec<Option<DefId>>,
    defs: Vec<Def>,
    scopes: Vec<Scope>,
    references: Vec<Reference>,
    errors: Vec<Diagnostic>,
    root_scope: ScopeId,
    current_scope: ScopeId,
    current_owner: Option<DefId>,
}

impl<'a> Resolver<'a> {
    fn new(program: &'a Program, file: &str) -> Self {
        let root = ScopeId::new(0);
        let root_scope = Scope::new(root, ScopeKind::Module, None, None);
        Self {
            file: file.to_owned(),
            program,
            item_defs: vec![None; program.items().len()],
            defs: Vec::new(),
            scopes: vec![root_scope],
            references: Vec::new(),
            errors: Vec::new(),
            root_scope: root,
            current_scope: root,
            current_owner: None,
        }
    }

    fn run(&mut self) {
        self.declare_builtins();
        self.predeclare_items();
        self.predeclare_events();
        self.resolve_items();
    }

    fn finish(self) -> Result<Resolution, ResolveError> {
        if self.errors.is_empty() {
            Ok(Resolution::new(
                self.defs,
                self.scopes,
                self.references,
                self.root_scope,
            ))
        } else {
            Err(ResolveError::new(self.errors))
        }
    }

    fn declare_builtins(&mut self) {
        for name in BUILTIN_FUNCTIONS {
            let id = self.add_def(DefKind::BuiltinFunction, name, ZERO_SPAN, None);
            self.insert_in_scope(self.root_scope, name, id);
        }
    }

    fn predeclare_items(&mut self) {
        let program = self.program;
        for (index, item) in program.items().iter().enumerate() {
            let def = self.predeclare_item(&item.kind, item.span);
            if let Some(slot) = self.item_defs.get_mut(index) {
                *slot = def;
            }
        }
    }

    fn predeclare_item(&mut self, kind: &ItemKind, span: ByteSpan) -> Option<DefId> {
        match kind {
            ItemKind::Function(function) => {
                self.declare_global(DefKind::Function, &function.name, span)
            }
            ItemKind::Struct(item) => {
                let id = self.declare_global(DefKind::StructType, &item.name, span)?;
                let mut seen = std::collections::BTreeSet::new();
                for field in &item.fields {
                    self.declare_member(&mut seen, DefKind::Field, &field.name, id, span);
                }
                Some(id)
            }
            ItemKind::Enum(item) => {
                let id = self.declare_global(DefKind::EnumType, &item.name, span)?;
                let mut seen = std::collections::BTreeSet::new();
                for variant in &item.variants {
                    self.declare_member(&mut seen, DefKind::EnumVariant, &variant.name, id, span);
                }
                Some(id)
            }
            ItemKind::State(state) => self.declare_global(DefKind::StateType, &state.name, span),
            ItemKind::Entry(entry) => self.declare_global(DefKind::Entry, &entry.name, span),
            ItemKind::Pipeline(pipeline) => {
                self.declare_global(DefKind::Pipeline, &pipeline.name, span)
            }
            ItemKind::Global(statement) => {
                if let StmtKind::Let(let_stmt) = &statement.kind {
                    let kind = if let_stmt.keyword == bpc_parser::ast::LetKeyword::Const {
                        DefKind::Const
                    } else {
                        DefKind::Global
                    };
                    self.declare_global(kind, &let_stmt.name, statement.span)
                } else {
                    None
                }
            }
            ItemKind::Fire(_) | ItemKind::Import(_) | ItemKind::Trait(_) | ItemKind::Impl(_) => {
                None
            }
        }
    }

    fn declare_member(
        &mut self,
        seen: &mut std::collections::BTreeSet<String>,
        kind: DefKind,
        name: &str,
        owner: DefId,
        span: ByteSpan,
    ) {
        if !seen.insert(name.to_owned()) {
            self.duplicate_error(name, kind, span);
            return;
        }
        let _ = self.add_def(kind, name, span, Some(owner));
    }

    fn declare_global(&mut self, kind: DefKind, name: &str, span: ByteSpan) -> Option<DefId> {
        if self.lookup_in_scope(self.root_scope, name).is_some() {
            self.duplicate_error(name, kind, span);
            return None;
        }
        let id = self.add_def(kind, name, span, None);
        self.insert_in_scope(self.root_scope, name, id);
        Some(id)
    }

    fn add_def(
        &mut self,
        kind: DefKind,
        name: &str,
        span: ByteSpan,
        owner: Option<DefId>,
    ) -> DefId {
        let id = DefId::new(self.defs.len());
        self.defs
            .push(Def::new(id, kind, name.to_owned(), span, owner));
        id
    }

    fn define(
        &mut self,
        kind: DefKind,
        name: &str,
        span: ByteSpan,
        owner: Option<DefId>,
    ) -> Option<DefId> {
        if self.scope_lookup_direct(self.current_scope, name).is_some() {
            self.duplicate_error(name, kind, span);
            return None;
        }
        let id = self.add_def(kind, name, span, owner);
        self.insert_in_scope(self.current_scope, name, id);
        Some(id)
    }

    fn insert_in_scope(&mut self, scope: ScopeId, name: &str, id: DefId) {
        if let Some(scope) = self.scopes.get_mut(scope.index()) {
            let _ = scope.insert(name.to_owned(), id);
        }
    }

    fn insert_current(&mut self, name: &str, id: DefId) {
        self.insert_in_scope(self.current_scope, name, id);
    }

    fn lookup_in_scope(&self, scope: ScopeId, name: &str) -> Option<DefId> {
        let mut current = Some(scope);
        while let Some(id) = current {
            let scope = self.scopes.get(id.index())?;
            if let Some(found) = scope.lookup_direct(name) {
                return Some(found);
            }
            current = scope.parent();
        }
        None
    }

    fn scope_lookup_direct(&self, scope: ScopeId, name: &str) -> Option<DefId> {
        self.scopes
            .get(scope.index())
            .and_then(|info| info.lookup_direct(name))
    }

    fn def(&self, id: DefId) -> Option<&Def> {
        self.defs.get(id.index())
    }

    fn create_scope(
        &mut self,
        kind: ScopeKind,
        parent: Option<ScopeId>,
        owner: Option<DefId>,
    ) -> ScopeId {
        let id = ScopeId::new(self.scopes.len());
        self.scopes.push(Scope::new(id, kind, parent, owner));
        id
    }

    fn record_reference(&mut self, name: &str, target: DefId, span: ByteSpan) {
        self.references.push(Reference::new(
            name.to_owned(),
            target,
            span,
            self.current_scope,
        ));
    }

    fn unknown_name_error(&mut self, name: &str, span: ByteSpan) {
        self.error(
            "E0101",
            format!("cannot find '{name}' in this scope"),
            span,
            "declare it before use or check the spelling",
        );
    }

    fn duplicate_error(&mut self, name: &str, kind: DefKind, span: ByteSpan) {
        if kind == DefKind::Function {
            self.error(
                "E0107",
                format!("function '{name}' is already declared"),
                span,
                "rename one of the functions or remove the duplicate",
            );
            return;
        }
        self.error(
            "E0102",
            format!("'{name}' is already declared"),
            span,
            "rename the declaration or remove the duplicate",
        );
    }

    fn error(&mut self, code: &str, message: String, span: ByteSpan, help: &str) {
        let created = Diagnostic::try_new(code, Severity::Error, Stage::Frontend, message);
        if let Ok(diagnostic) = created {
            self.errors.push(
                diagnostic
                    .with_file(self.file.clone())
                    .with_span(span)
                    .with_help(help),
            );
        }
    }
}
