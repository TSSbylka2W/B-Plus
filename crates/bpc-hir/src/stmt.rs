use crate::expr::{HirExpr, HirLiteral};
use crate::ids::{EnumId, LocalId};
use bpc_diagnostics::ByteSpan;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirBlock {
    pub statements: Vec<HirStmt>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirStmt {
    pub kind: HirStmtKind,
    pub span: ByteSpan,
}

impl HirStmt {
    pub const fn new(kind: HirStmtKind, span: ByteSpan) -> Self {
        Self { kind, span }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HirStmtKind {
    Let {
        local: LocalId,
        init: Option<HirExpr>,
    },
    Expr(HirExpr),
    ForRange {
        local: LocalId,
        start: HirExpr,
        end: HirExpr,
        inclusive: bool,
        body: HirBlock,
    },
    ForC {
        init: Box<HirStmt>,
        condition: HirExpr,
        step: Box<HirStmt>,
        body: HirBlock,
    },
    While {
        condition: HirExpr,
        body: HirBlock,
    },
    Loop(HirBlock),
    PropertyAssign {
        target: String,
        value: HirExpr,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HirPattern {
    Wildcard,
    Binding(LocalId),
    Literal(HirLiteral),
    EnumVariant {
        enum_id: EnumId,
        variant: u32,
    },
    EnumVariantPayload {
        enum_id: EnumId,
        variant: u32,
        fields: Vec<Self>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirArm {
    pub pattern: HirPattern,
    pub guard: Option<HirExpr>,
    pub body: HirExpr,
    pub span: ByteSpan,
}
