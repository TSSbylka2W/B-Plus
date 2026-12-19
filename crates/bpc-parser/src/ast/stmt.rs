use super::expr::Expr;
use super::ty::TypeExpr;
use bpc_diagnostics::ByteSpan;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Block {
    pub statements: Vec<Stmt>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: ByteSpan,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LetKeyword {
    Let,
    Var,
    Const,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LetStmt {
    pub keyword: LetKeyword,
    pub keyword_span: ByteSpan,
    pub mutable: bool,
    pub name: String,
    pub ty: Option<TypeExpr>,
    pub init: Option<Expr>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ForRangeStmt {
    pub name: String,
    pub start: Expr,
    pub end: Expr,
    pub inclusive: bool,
    pub body: Block,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ForCStmt {
    pub init: Box<Stmt>,
    pub condition: Expr,
    pub step: Box<Stmt>,
    pub body: Block,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StmtKind {
    Let(LetStmt),
    Expr(Expr),
    ForRange(ForRangeStmt),
    ForC(ForCStmt),
    While { condition: Expr, body: Block },
    Loop(Block),
}

impl Stmt {
    #[must_use]
    pub const fn new(kind: StmtKind, span: ByteSpan) -> Self {
        Self { kind, span }
    }
}
