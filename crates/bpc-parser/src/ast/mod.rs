pub mod expr;
pub mod item;
pub mod op;
pub mod pattern;
pub mod stmt;
pub mod ty;

pub use expr::{Expr, ExprKind, FieldInit, Literal, MatchArm, SizeofOperand};
pub use item::{
    Attribute, EntryItem, EnumItem, FieldDef, FireItem, FunctionItem, ImportItem, Item, ItemKind,
    Param, PipelineItem, PipelinePass, PipelineResource, StateItem, StateMember, StructItem,
    Transition,
};
pub use op::{AssignOp, BinaryOp, UnaryOp};
pub use pattern::Pattern;
pub use stmt::{Block, ForCStmt, ForRangeStmt, LetKeyword, LetStmt, Stmt, StmtKind};
pub use ty::TypeExpr;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TestItem {
    pub name: String,
    pub body: Block,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Program {
    items: Vec<Item>,
    tests: Vec<TestItem>,
}

impl Program {
    #[must_use]
    pub const fn new(items: Vec<Item>) -> Self {
        Self {
            items,
            tests: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_tests(mut self, tests: Vec<TestItem>) -> Self {
        self.tests = tests;
        self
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
