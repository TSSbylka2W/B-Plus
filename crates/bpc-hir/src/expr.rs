use crate::ids::{EnumId, FunctionId, GlobalId, LocalId, StructId};
use crate::stmt::HirBlock;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{AssignOp, BinaryOp, UnaryOp};
use bpc_resolver::DefId;
use bpc_typecheck::Ty;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HirLiteral {
    Int { value: u128, text: String },
    Float(String),
    String(String),
    Char(String),
    Byte(String),
    ByteString(String),
    Bool(bool),
    Null,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirFieldInit {
    pub index: u32,
    pub value: HirExpr,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirExpr {
    pub kind: HirExprKind,
    pub ty: Ty,
    pub span: ByteSpan,
}

impl HirExpr {
    pub const fn new(kind: HirExprKind, ty: Ty, span: ByteSpan) -> Self {
        Self { kind, ty, span }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HirExprKind {
    Literal(HirLiteral),
    Local(LocalId),
    Global(GlobalId),
    Function(FunctionId),
    EnumVariant {
        enum_id: EnumId,
        variant: u32,
    },
    EnumVariantPayload {
        enum_id: EnumId,
        variant: u32,
        fields: Vec<HirExpr>,
    },
    Opaque {
        name: String,
        def: Option<DefId>,
    },
    Binary {
        op: BinaryOp,
        left: Box<HirExpr>,
        right: Box<HirExpr>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<HirExpr>,
    },
    Call {
        callee: Box<HirExpr>,
        args: Vec<HirExpr>,
    },
    Field {
        object: Box<HirExpr>,
        name: String,
        index: Option<u32>,
    },
    Index {
        object: Box<HirExpr>,
        index: Box<HirExpr>,
        proven: bool,
    },
    Slice(Box<HirExpr>),
    Array(Vec<HirExpr>),
    ArrayRepeat {
        element: Box<HirExpr>,
        count: u64,
    },
    Struct {
        struct_id: StructId,
        fields: Vec<HirFieldInit>,
    },
    If {
        condition: Box<HirExpr>,
        then_block: HirBlock,
        else_branch: Option<Box<HirExpr>>,
    },
    Match {
        scrutinee: Box<HirExpr>,
        arms: Vec<crate::stmt::HirArm>,
    },
    Block(HirBlock),
    Range {
        start: Option<Box<HirExpr>>,
        end: Option<Box<HirExpr>>,
        inclusive: bool,
    },
    Assign {
        target: Box<HirExpr>,
        op: AssignOp,
        value: Box<HirExpr>,
    },
    Return(Option<Box<HirExpr>>),
    Break,
    Continue,
    Try(Box<HirExpr>),
    Cast {
        operand: Box<HirExpr>,
        target: Ty,
    },
}
