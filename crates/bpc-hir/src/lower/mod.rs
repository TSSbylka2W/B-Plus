mod aggregate;
mod expr;
mod item_flags;
mod items;
mod literal;
mod pattern;
mod pin;
mod pipeline;
mod scan_calls;
mod stmt;
mod top;
mod types;

use crate::error::HirError;
use crate::ids::{EnumId, FunctionId, GlobalId, LocalId, StateId, StructId};
use crate::module::{
    HirEntry, HirEnum, HirFire, HirFunction, HirGlobal, HirLocal, HirPipeline, HirProgram,
    HirState, HirStruct,
};
use crate::stmt::HirBlock;
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use bpc_parser::ast::{Expr, Program, TypeExpr};
use bpc_resolver::{DefId, Resolution};
use bpc_typecheck::{CheckedProgram, Ty};
use std::collections::{HashMap, HashSet};

pub fn lower_program(
    program: &Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    file: &str,
) -> Result<HirProgram, HirError> {
    lower_program_with_proven_indices(program, resolution, checked, file, &HashSet::new())
}

pub fn lower_program_with_proven_indices<S: std::hash::BuildHasher>(
    program: &Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    file: &str,
    proven_indices: &HashSet<ByteSpan, S>,
) -> Result<HirProgram, HirError> {
    let proven: HashSet<ByteSpan> = proven_indices.iter().copied().collect();
    let mut lowerer = Lowerer::new(program, resolution, checked, file, &proven);
    lowerer.run();
    lowerer.finish()
}

pub fn lower_program_with_providers<S: std::hash::BuildHasher>(
    program: &Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    file: &str,
    proven_indices: &HashSet<ByteSpan, S>,
    providers: &bpc_services::ProviderPlan,
) -> Result<HirProgram, HirError> {
    let mut hir =
        lower_program_with_proven_indices(program, resolution, checked, file, proven_indices)?;
    hir.providers = providers.clone();
    Ok(hir)
}

#[derive(Clone, Copy, Debug)]
pub enum Binding {
    Local(LocalId),
    Global(GlobalId),
}

pub struct Lowerer<'a> {
    pub program: &'a Program,
    pub resolution: &'a Resolution,
    pub checked: &'a CheckedProgram,
    pub file: String,
    pub errors: Vec<Diagnostic>,
    pub structs: Vec<HirStruct>,
    pub struct_ids: HashMap<DefId, StructId>,
    pub enums: Vec<HirEnum>,
    pub enum_ids: HashMap<DefId, EnumId>,
    pub functions: Vec<HirFunction>,
    pub function_ids: HashMap<DefId, FunctionId>,
    pub globals: Vec<HirGlobal>,
    pub global_ids: HashMap<DefId, GlobalId>,
    pub states: Vec<HirState>,
    pub state_ids: HashMap<DefId, StateId>,
    pub entries: Vec<HirEntry>,
    pub fires: Vec<HirFire>,
    pub pipelines: Vec<HirPipeline>,
    pub references: HashMap<ByteSpan, DefId>,
    pub locals: Vec<HirLocal>,
    pub env: Vec<HashMap<String, Binding>>,
    pub proven_indices: HashSet<ByteSpan>,
}

impl<'a> Lowerer<'a> {
    fn new(
        program: &'a Program,
        resolution: &'a Resolution,
        checked: &'a CheckedProgram,
        file: &str,
        proven_indices: &HashSet<ByteSpan>,
    ) -> Self {
        let references = resolution
            .references()
            .iter()
            .map(|reference| (reference.span(), reference.target()))
            .collect();
        Self {
            program,
            resolution,
            checked,
            file: file.to_owned(),
            errors: Vec::new(),
            structs: Vec::new(),
            struct_ids: HashMap::new(),
            enums: Vec::new(),
            enum_ids: HashMap::new(),
            functions: Vec::new(),
            function_ids: HashMap::new(),
            globals: Vec::new(),
            global_ids: HashMap::new(),
            states: Vec::new(),
            state_ids: HashMap::new(),
            entries: Vec::new(),
            fires: Vec::new(),
            pipelines: Vec::new(),
            references,
            locals: Vec::new(),
            env: Vec::new(),
            proven_indices: proven_indices.clone(),
        }
    }

    fn finish(self) -> Result<HirProgram, HirError> {
        if self.errors.is_empty() {
            Ok(HirProgram {
                structs: self.structs,
                enums: self.enums,
                functions: self.functions,
                globals: self.globals,
                states: self.states,
                entries: self.entries,
                fires: self.fires,
                pipelines: self.pipelines,
                layouts: self.checked.layouts().clone(),
                providers: bpc_services::ProviderPlan::default(),
            })
        } else {
            Err(HirError::new(self.errors))
        }
    }

    fn run(&mut self) {
        self.predeclare_structs();
        self.predeclare_enums();
        self.predeclare_functions();
        self.predeclare_globals();
        self.predeclare_states();
        self.lower_module_globals();
        self.lower_functions();
        self.lower_states();
        self.lower_entries();
        self.lower_fires();
        self.lower_pipelines();
    }

    pub fn error(&mut self, code: &str, message: String, span: ByteSpan, help: &str) {
        let created = Diagnostic::try_new(code, Severity::Error, Stage::Hir, message);
        if let Ok(diagnostic) = created {
            self.errors.push(
                diagnostic
                    .with_file(self.file.clone())
                    .with_span(span)
                    .with_help(help),
            );
        }
    }

    pub fn ty_of_expr(&self, expr: &Expr) -> Ty {
        self.checked.ty_of_expr(expr).cloned().unwrap_or(Ty::Any)
    }

    pub fn resolve_type(&self, ty: &TypeExpr) -> Ty {
        types::resolve_type(ty, self.resolution)
    }

    pub fn reset_locals(&mut self) {
        self.locals.clear();
        self.env.clear();
        self.env.push(HashMap::new());
    }

    pub fn push_env(&mut self) {
        self.env.push(HashMap::new());
    }

    pub fn pop_env(&mut self) {
        self.env.pop();
    }

    pub fn bind(&mut self, name: &str, binding: Binding) {
        if let Some(scope) = self.env.last_mut() {
            scope.insert(name.to_owned(), binding);
        }
    }

    pub fn lookup_binding(&self, name: &str) -> Option<Binding> {
        self.env
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    pub fn new_local(
        &mut self,
        name: &str,
        ty: Ty,
        mutable: bool,
        align: u32,
        flags: bpc_parser::QualifierFlags,
        span: ByteSpan,
    ) -> LocalId {
        let id = LocalId::new(self.locals.len());
        self.locals.push(HirLocal {
            id,
            name: name.to_owned(),
            ty,
            mutable,
            align: align.max(1),
            unique: flags.unique,
            disjoint: flags.disjoint,
            span,
        });
        id
    }

    pub fn empty_block(span: ByteSpan) -> HirBlock {
        HirBlock {
            statements: Vec::new(),
            span,
        }
    }
}
