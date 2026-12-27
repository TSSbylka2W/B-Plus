use super::Pattern;
use super::op::{AssignOp, BinaryOp, UnaryOp};
use super::stmt::Block;
use super::ty::TypeExpr;
use bpc_diagnostics::ByteSpan;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Literal {
    Int(String),
    Float(String),
    String(String),
    Char(String),
    Byte(String),
    ByteString(String),
    Bool(bool),
    Null,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FieldInit {
    pub name: String,
    pub value: Expr,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SizeofOperand {
    Type(TypeExpr),
    Expr(Box<Expr>),
}

pub type NamedArguments = Vec<Option<String>>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: ByteSpan,
    pub named_arguments: Option<NamedArguments>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ExprKind {
    Literal(Literal),
    Identifier(String),
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    Member {
        object: Box<Expr>,
        name: String,
    },
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
    Array(Vec<Expr>),
    ArrayRepeat {
        element: Box<Expr>,
        count: u64,
    },
    StructLiteral {
        name: String,
        fields: Vec<FieldInit>,
    },
    If {
        condition: Box<Expr>,
        then_branch: Block,
        else_branch: Option<Box<Expr>>,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    Block(Block),
    Range {
        start: Option<Box<Expr>>,
        end: Option<Box<Expr>>,
        inclusive: bool,
    },
    Assign {
        target: Box<Expr>,
        op: AssignOp,
        value: Box<Expr>,
    },
    Return(Option<Box<Expr>>),
    Break,
    Continue,
    Try(Box<Expr>),
    Sizeof(SizeofOperand),
    Alignof(SizeofOperand),
    Cast {
        operand: Box<Expr>,
        target: TypeExpr,
    },
    Paren(Box<Expr>),
}

impl Expr {
    #[must_use]
    pub const fn new(kind: ExprKind, span: ByteSpan) -> Self {
        Self {
            kind,
            span,
            named_arguments: None,
        }
    }

    #[must_use]
    pub fn with_named_arguments(mut self, named_arguments: Option<NamedArguments>) -> Self {
        self.named_arguments = named_arguments;
        self
    }
}
