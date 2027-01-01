use crate::ids::{BlockId, RegId};
use bpc_diagnostics::ByteSpan;
use bpc_hir::{EnumId, FunctionId, GlobalId, StructId};
use bpc_parser::ast::{AssignOp, BinaryOp, UnaryOp};
use bpc_resolver::DefId;
use bpc_typecheck::Ty;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BirProgram {
    pub globals: Vec<BirGlobal>,
    pub functions: Vec<BirFunction>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BirGlobal {
    pub id: GlobalId,
    pub def: DefId,
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BirFunction {
    pub id: FunctionId,
    pub def: DefId,
    pub name: String,
    pub params: Vec<RegId>,
    pub param_ranges: Vec<Option<(i64, i64)>>,
    pub param_min_lengths: Vec<Option<u64>>,
    pub return_range: Option<(i64, i64)>,
    pub total: bool,
    pub secret: bool,
    pub return_type: Ty,
    pub regs: Vec<BirReg>,
    pub blocks: Vec<BirBlock>,
    pub entry: BlockId,
    pub spans: Vec<Vec<ByteSpan>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BirReg {
    pub ty: Ty,
    pub align: u32,
    pub unique: bool,
    pub disjoint: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BirBlock {
    pub instrs: Vec<BirInstr>,
    pub terminator: Option<BirTerminator>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BirConst {
    Int(u128),
    Float(String),
    String(String),
    Char(String),
    Byte(String),
    ByteString(String),
    Bool(bool),
    Null,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Place {
    pub root: PlaceRoot,
    pub path: Vec<Projection>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlaceRoot {
    Reg(RegId),
    Deref(RegId),
    Global(GlobalId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Projection {
    Field(u32),
    EnumField { variant: u32, field: u32 },
    Index { index: RegId, proven: bool },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BirPattern {
    Wildcard,
    Binding(RegId),
    Literal(BirConst),
    EnumVariant { enum_id: EnumId, variant: u32 },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BirInstr {
    Const {
        dest: RegId,
        value: BirConst,
    },
    Copy {
        dest: RegId,
        source: RegId,
    },
    Binary {
        dest: RegId,
        op: BinaryOp,
        left: RegId,
        right: RegId,
    },
    Unary {
        dest: RegId,
        op: UnaryOp,
        operand: RegId,
    },
    AssignOp {
        dest: RegId,
        op: AssignOp,
        left: RegId,
        right: RegId,
    },
    Cast {
        dest: RegId,
        operand: RegId,
        target: Ty,
    },
    FunctionRef {
        dest: RegId,
        function: FunctionId,
    },
    Call {
        dest: RegId,
        callee: RegId,
        args: Vec<RegId>,
    },
    EnumVariant {
        dest: RegId,
        enum_id: EnumId,
        variant: u32,
        fields: Vec<RegId>,
    },
    EnumTag {
        dest: RegId,
        value: RegId,
    },
    Array {
        dest: RegId,
        elements: Vec<RegId>,
    },
    ArrayRepeat {
        dest: RegId,
        element: RegId,
        count: u64,
    },
    Slice {
        dest: RegId,
        place: Place,
        length: u64,
    },
    Struct {
        dest: RegId,
        struct_id: StructId,
        fields: Vec<(u32, RegId)>,
    },
    Load {
        dest: RegId,
        place: Place,
    },
    AddressOf {
        dest: RegId,
        place: Place,
    },
    Store {
        place: Place,
        value: RegId,
    },
    LoadGlobal {
        dest: RegId,
        global: GlobalId,
    },
    StoreGlobal {
        global: GlobalId,
        value: RegId,
    },
    Opaque {
        dest: RegId,
        name: String,
        def: Option<DefId>,
    },
    ReadEvent {
        dest: RegId,
        events: Vec<String>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BirTerminator {
    Goto(BlockId),
    Branch {
        condition: RegId,
        then_block: BlockId,
        else_block: BlockId,
    },
    Return(Option<RegId>),
    Unreachable,
}
