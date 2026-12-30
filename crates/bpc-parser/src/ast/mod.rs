pub mod expr;
pub mod item;
pub mod op;
pub mod pattern;
pub mod stmt;
pub mod ty;
mod type_text;
mod type_text_const;

pub use expr::{Expr, ExprKind, FieldInit, Literal, MatchArm, NamedArguments, SizeofOperand};
pub use item::{
    AssocTypeBinding, AssocTypeDecl, Attribute, ContractClause, ContractKind, EntryItem, EnumItem,
    EnumVariantDef, FieldDef, FireItem, FunctionItem, ImplItem, ImportItem, Item, ItemKind, Param,
    PipelineItem, PipelinePass, PipelineResource, StateItem, StateMember, StructItem, TraitBound,
    TraitItem, TraitMethod, Transition,
};
pub use op::{AssignOp, BinaryOp, UnaryOp};
pub use pattern::Pattern;
pub use stmt::{Block, ForCStmt, ForRangeStmt, LetKeyword, LetStmt, Stmt, StmtKind};
pub use ty::{ConstExpr, RangeBound, TypeExpr, int_bounds, valid_range, valid_range_bounds};
pub use type_text::parse_const_expr;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TestItem {
    pub name: String,
    pub body: Block,
    pub provided: Vec<String>,
    pub properties: Vec<Param>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceFile {
    pub path: String,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Program {
    items: Vec<Item>,
    tests: Vec<TestItem>,
    source_files: Vec<SourceFile>,
    forbid_unsafe: bool,
}

impl Program {
    #[must_use]
    pub const fn new(items: Vec<Item>) -> Self {
        Self {
            items,
            tests: Vec::new(),
            source_files: Vec::new(),
            forbid_unsafe: false,
        }
    }

    #[must_use]
    pub fn with_source_files(mut self, source_files: Vec<SourceFile>) -> Self {
        self.source_files = source_files;
        self
    }

    #[must_use]
    pub fn source_files(&self) -> &[SourceFile] {
        &self.source_files
    }

    #[must_use]
    pub fn file_for_span(&self, span: bpc_diagnostics::ByteSpan) -> Option<&str> {
        self.source_files
            .iter()
            .find(|file| span.start() >= file.start && span.end() <= file.end)
            .map(|file| file.path.as_str())
    }

    #[must_use]
    pub fn with_tests(mut self, tests: Vec<TestItem>) -> Self {
        self.tests = tests;
        self
    }

    #[must_use]
    pub const fn with_forbid_unsafe(mut self, forbid_unsafe: bool) -> Self {
        self.forbid_unsafe = forbid_unsafe;
        self
    }

    #[must_use]
    pub const fn forbid_unsafe(&self) -> bool {
        self.forbid_unsafe
    }

    #[must_use]
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    #[must_use]
    pub fn tests(&self) -> &[TestItem] {
        &self.tests
    }
}
