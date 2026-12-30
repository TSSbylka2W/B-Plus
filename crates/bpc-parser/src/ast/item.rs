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
    Trait(TraitItem),
    Impl(ImplItem),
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
pub struct TraitBound {
    pub ty: String,
    pub trait_name: String,
    pub span: ByteSpan,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContractKind {
    Requires,
    Ensures,
    Decreases,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContractClause {
    pub kind: ContractKind,
    pub expr: Expr,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FunctionItem {
    pub name: String,
    pub type_params: Vec<String>,
    pub const_params: Vec<String>,
    pub bounds: Vec<TraitBound>,
    pub exported: bool,
    pub public: bool,
    pub attributes: Vec<Attribute>,
    pub params: Vec<Param>,
    pub return_type: TypeExpr,
    pub clauses: Vec<ContractClause>,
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
    pub offset: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructItem {
    pub name: String,
    pub type_params: Vec<String>,
    pub const_params: Vec<String>,
    pub is_view: bool,
    pub attributes: Vec<Attribute>,
    pub fields: Vec<FieldDef>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnumItem {
    pub name: String,
    pub type_params: Vec<String>,
    pub const_params: Vec<String>,
    pub attributes: Vec<Attribute>,
    pub variants: Vec<EnumVariantDef>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnumVariantDef {
    pub name: String,
    pub fields: Vec<TypeExpr>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StateItem {
    pub name: String,
    pub final_state: bool,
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
    pub timeout: Option<Expr>,
    pub guard: Option<Expr>,
    pub target: String,
    pub body: Option<Block>,
    pub span: ByteSpan,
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraitItem {
    pub name: String,
    pub type_params: Vec<String>,
    pub constraints: Vec<Attribute>,
    pub types: Vec<AssocTypeDecl>,
    pub methods: Vec<TraitMethod>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssocTypeDecl {
    pub name: String,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssocTypeBinding {
    pub name: String,
    pub ty: TypeExpr,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraitMethod {
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: TypeExpr,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImplItem {
    pub trait_name: String,
    pub type_name: String,
    pub type_params: Vec<String>,
    pub bounds: Vec<TraitBound>,
    pub types: Vec<AssocTypeBinding>,
    pub methods: Vec<FunctionItem>,
}
