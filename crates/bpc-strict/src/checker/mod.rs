mod cache;
mod expr;
mod rules;

use crate::error::StrictError;
use crate::literal::{int_kind, integer_limit, parse_integer};
use bpc_diagnostics::{ByteSpan, Diagnostic, Edit, Fix, FixSafety, Severity, Stage};
use bpc_parser::ast::{
    EntryItem, FireItem, FunctionItem, ItemKind, PipelineItem, Program, StateItem, StateMember,
    Stmt, StmtKind, TypeExpr,
};
use bpc_resolver::Resolution;
use bpc_typecheck::CheckedProgram;
pub use cache::{StrictCache, StrictCacheEntry, StrictCacheOutcome, check_strict_with_cache};
pub use rules::{
    check_hard_style, check_hard_style_syntax, check_hard_style_syntax_with_source,
    check_hard_style_with_source,
};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug, Default)]
pub struct StrictAnalysis {
    proven_indices: HashSet<ByteSpan>,
}

impl StrictAnalysis {
    #[must_use]
    pub fn is_proven_index(&self, span: ByteSpan) -> bool {
        self.proven_indices.contains(&span)
    }

    #[must_use]
    pub fn proven_indices(&self) -> &HashSet<ByteSpan> {
        &self.proven_indices
    }
}

pub fn check_strict(
    program: &Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    file: &str,
) -> Result<(), StrictError> {
    check_strict_with_analysis(program, resolution, checked, file).map(|_| ())
}

pub fn check_strict_with_analysis(
    program: &Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    file: &str,
) -> Result<StrictAnalysis, StrictError> {
    let manifests = BTreeMap::new();
    check_strict_with_cache(program, resolution, checked, file, None, &manifests)
        .map(|outcome| outcome.analysis)
}

pub struct Checker<'a> {
    pub(crate) program: &'a Program,
    pub(crate) resolution: &'a Resolution,
    pub(crate) checked: &'a CheckedProgram,
    pub(crate) file: String,
    pub(crate) errors: Vec<Diagnostic>,
}

impl<'a> Checker<'a> {
    pub(super) fn new(
        program: &'a Program,
        resolution: &'a Resolution,
        checked: &'a CheckedProgram,
        file: &str,
    ) -> Self {
        Self {
            program,
            resolution,
            checked,
            file: file.to_owned(),
            errors: Vec::new(),
        }
    }

    pub(super) fn run(&mut self, skipped: &std::collections::BTreeSet<usize>) {
        let program = self.program;
        for (index, item) in program.items().iter().enumerate() {
            match &item.kind {
                ItemKind::Function(function) => {
                    if !skipped.contains(&index) {
                        self.check_function(function);
                    }
                }
                ItemKind::Entry(entry) => self.check_entry(entry),
                ItemKind::Fire(fire) => self.check_fire(fire),
                ItemKind::State(state) => self.check_state(state),
                ItemKind::Pipeline(pipeline) => self.check_pipeline(pipeline),
                ItemKind::Global(statement) => {
                    self.check_stmt(statement);
                }
                ItemKind::Struct(_)
                | ItemKind::Enum(_)
                | ItemKind::Import(_)
                | ItemKind::Trait(_)
                | ItemKind::Impl(_) => {}
            }
        }
    }

    fn check_function(&mut self, function: &FunctionItem) {
        let diverges = self.check_block(&function.body);
        if !is_void(&function.return_type) && !diverges {
            self.error(
                "E0406",
                format!(
                    "function `{}` may finish without returning a value",
                    function.name
                ),
                function.body.span,
                "return a value on every control-flow path",
            );
        }
    }

    fn check_entry(&mut self, entry: &EntryItem) {
        self.check_block(&entry.body);
    }

    fn check_fire(&mut self, fire: &FireItem) {
        for arg in &fire.args {
            self.check_expr(arg);
        }
    }

    fn check_state(&mut self, state: &StateItem) {
        for member in &state.members {
            match member {
                StateMember::Var(statement) => {
                    self.check_stmt(statement);
                }
                StateMember::Entry(block) | StateMember::Exit(block) => {
                    self.check_block(block);
                }
                StateMember::Transition(transition) => {
                    if let Some(guard) = &transition.guard {
                        self.check_expr(guard);
                    }
                    if let Some(body) = &transition.body {
                        self.check_block(body);
                    }
                }
            }
        }
    }

    fn check_pipeline(&mut self, pipeline: &PipelineItem) {
        for resource in &pipeline.resources {
            for statement in &resource.statements {
                self.check_stmt(statement);
            }
        }
        for pass in &pipeline.passes {
            for statement in &pass.statements {
                self.check_stmt(statement);
            }
        }
    }

    pub(crate) fn check_stmt(&mut self, statement: &Stmt) -> bool {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &let_stmt.init {
                    self.check_expr(init);
                }
                false
            }
            StmtKind::Expr(expr) => self.check_expr(expr),
            StmtKind::ForRange(for_range) => {
                self.check_expr(&for_range.start);
                self.check_expr(&for_range.end);
                self.check_block(&for_range.body);
                false
            }
            StmtKind::ForC(for_c) => {
                self.check_stmt(&for_c.init);
                self.check_expr(&for_c.condition);
                self.check_stmt(&for_c.step);
                self.check_block(&for_c.body);
                false
            }
            StmtKind::While { condition, body } => {
                self.check_expr(condition);
                self.check_block(body);
                false
            }
            StmtKind::Loop(body) => {
                self.check_block(body);
                false
            }
        }
    }

    pub(crate) fn check_int_literal(&mut self, span: ByteSpan, text: &str, negative: bool) {
        let Some(ty) = self.checked.ty_of(span).cloned() else {
            return;
        };
        let Some(kind) = int_kind(&ty) else {
            return;
        };
        let Some(value) = parse_integer(text) else {
            return;
        };
        if value > integer_limit(kind, negative) {
            let kind_name = kind.name();
            self.error(
                "E0404",
                format!("integer literal `{text}` does not fit in `{kind_name}`"),
                span,
                "use a wider integer type or a smaller literal",
            );
        }
    }

    pub(crate) fn error(&mut self, code: &str, message: String, span: ByteSpan, help: &str) {
        self.error_with_fix(code, message, span, help, None);
    }

    pub(crate) fn error_with_fix(
        &mut self,
        code: &str,
        message: String,
        span: ByteSpan,
        help: &str,
        fix: Option<Fix>,
    ) {
        let created = Diagnostic::try_new(code, Severity::Error, Stage::Frontend, message);
        if let Ok(diagnostic) = created {
            let diagnostic = diagnostic
                .with_file(self.file.clone())
                .with_span(span)
                .with_help(help);
            let diagnostic = match fix {
                Some(fix) => diagnostic.with_fix(fix),
                None => diagnostic,
            };
            self.errors.push(diagnostic);
        }
    }

    pub(crate) fn removal_fix(title: &str, span: ByteSpan) -> Option<Fix> {
        let edit = Edit::try_new(span.start(), span.end(), "").ok()?;
        Fix::try_new(title, FixSafety::Safe, vec![edit]).ok()
    }
}

fn is_void(ty: &TypeExpr) -> bool {
    matches!(ty, TypeExpr::Named(name) if name == "void")
}
