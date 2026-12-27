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
pub struct Program {
    items: Vec<Item>,
    tests: Vec<TestItem>,
    forbid_unsafe: bool,
    allow_legacy_style: bool,
}

impl Program {
    #[must_use]
    pub const fn new(items: Vec<Item>) -> Self {
        Self {
            items,
            tests: Vec::new(),
            forbid_unsafe: false,
            allow_legacy_style: false,
        }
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
    pub const fn with_allow_legacy_style(mut self, allow_legacy_style: bool) -> Self {
        self.allow_legacy_style = allow_legacy_style;
        self
    }

    #[must_use]
    pub const fn forbid_unsafe(&self) -> bool {
        self.forbid_unsafe
    }

    #[must_use]
    pub const fn allow_legacy_style(&self) -> bool {
        self.allow_legacy_style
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
