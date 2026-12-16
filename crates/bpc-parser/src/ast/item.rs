use super::expr::Expr;
use super::stmt::{Block, Stmt};
use super::ty::TypeExpr;
use bpc_diagnostics::ByteSpan;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Item {
    pub kind: ItemKind,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ItemKind {
    Function(FunctionItem),
    Struct(StructItem),
    Enum(EnumItem),
    State(StateItem),
    Entry(EntryItem),
    Fire(FireItem),
    Pipeline(PipelineItem),
    Import(ImportItem),
    Global(Stmt),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportItem {
    pub path: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: TypeExpr,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FunctionItem {
    pub name: String,
    pub type_params: Vec<String>,
    pub exported: bool,
    pub params: Vec<Param>,
    pub return_type: TypeExpr,
    pub body: Block,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Attribute {
    pub name: String,
    pub arg: Option<String>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FieldDef {
    pub name: String,
    pub ty: TypeExpr,
    pub attributes: Vec<Attribute>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructItem {
    pub name: String,
    pub type_params: Vec<String>,
    pub attributes: Vec<Attribute>,
    pub fields: Vec<FieldDef>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnumItem {
    pub name: String,
    pub variants: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StateItem {
    pub name: String,
    pub members: Vec<StateMember>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StateMember {
    Var(Stmt),
    Entry(Block),
    Exit(Block),
    Transition(Transition),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Transition {
    pub event: String,
    pub guard: Option<Expr>,
    pub target: String,
    pub body: Option<Block>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EntryItem {
    pub name: String,
    pub body: Block,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FireItem {
    pub event: String,
    pub args: Vec<Expr>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PipelineItem {
    pub name: String,
    pub resources: Vec<PipelineResource>,
    pub passes: Vec<PipelinePass>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PipelineResource {
    pub name: String,
    pub statements: Vec<Stmt>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PipelinePass {
    pub name: String,
    pub statements: Vec<Stmt>,
}
