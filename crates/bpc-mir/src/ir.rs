use crate::ids::{MirBlockId, MirSlotId, MirVReg};
use bpc_hir::{BuiltinFunction, FunctionId, GlobalId};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_resolver::DefId;
use bpc_typecheck::{IntKind, Ty};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MirProgram {
    pub globals: Vec<MirGlobal>,
    pub functions: Vec<MirFunction>,
    pub builtins: Vec<(FunctionId, BuiltinFunction)>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MirGlobal {
    pub id: GlobalId,
    pub def: DefId,
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub bytes: u32,
    pub align: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MirFunction {
    pub id: FunctionId,
    pub def: DefId,
    pub name: String,
    pub params: Vec<MirVReg>,
    pub param_ranges: Vec<Option<(i64, i64)>>,
    pub param_min_lengths: Vec<Option<u64>>,
    pub return_range: Option<(i64, i64)>,
    pub total: bool,
    pub secret: bool,
    pub algebra: bpc_hir::AlgebraMode,
    pub neuro_flags: bpc_hir::NeuroFlags,
    pub sret: Option<MirVReg>,
    pub return_type: Ty,
    pub vregs: Vec<MirVRegInfo>,
    pub slots: Vec<MirSlot>,
    pub blocks: Vec<MirBlock>,
    pub entry: MirBlockId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MirVRegInfo {
    pub ty: Ty,
    pub unique: bool,
    pub disjoint: bool,
}

impl MirVRegInfo {
    pub fn plain(ty: Ty) -> Self {
        Self {
            ty,
            unique: false,
            disjoint: false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MirSlot {
    pub bytes: u32,
    pub align: u32,
    pub unique: bool,
    pub disjoint: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MirBlock {
    pub instrs: Vec<MirInstr>,
    pub terminator: Option<MirTerminator>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MirConst {
    Int(u64),
    Float(String),
    String(String),
    Char(String),
    Byte(String),
    ByteString(String),
    Null,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MirInstr {
    Const {
        dest: MirVReg,
        value: MirConst,
    },
    Copy {
        dest: MirVReg,
        source: MirVReg,
    },
    Binary {
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
    },
    MulHigh {
        dest: MirVReg,
        left: MirVReg,
        right: MirVReg,
    },
    VectorBinary {
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        ty: Ty,
    },
    VectorUnary {
        dest: MirVReg,
        op: UnaryOp,
        operand: MirVReg,
        ty: Ty,
    },
    VectorCompare {
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        ty: Ty,
    },
    ScanEq {
        dest: MirVReg,
        source: MirVReg,
        byte: MirVReg,
        ty: Ty,
    },
    ShuffleLut {
        dest: MirVReg,
        data: MirVReg,
        table: MirVReg,
        ty: Ty,
    },
    Unary {
        dest: MirVReg,
        op: UnaryOp,
        operand: MirVReg,
    },
    Cast {
        dest: MirVReg,
        operand: MirVReg,
        target: Ty,
    },
    FuncAddr {
        dest: MirVReg,
        function: FunctionId,
    },
    Call {
        dest: Option<MirVReg>,
        callee: MirVReg,
        args: Vec<MirVReg>,
        sret: Option<MirVReg>,
    },
    SlotAddr {
        dest: MirVReg,
        slot: MirSlotId,
    },
    GlobalAddr {
        dest: MirVReg,
        global: GlobalId,
    },
    Offset {
        dest: MirVReg,
        base: MirVReg,
        bytes: i64,
    },
    Index {
        dest: MirVReg,
        base: MirVReg,
        index: MirVReg,
        scale: u32,
    },
    Load {
        dest: MirVReg,
        address: MirVReg,
        ty: Ty,
    },
    Store {
        address: MirVReg,
        value: MirVReg,
        ty: Ty,
    },
    LoadBe {
        dest: MirVReg,
        address: MirVReg,
        kind: IntKind,
    },
    StoreBe {
        address: MirVReg,
        value: MirVReg,
        kind: IntKind,
    },
    MemCopy {
        dest: MirVReg,
        source: MirVReg,
        bytes: u64,
    },
    Zero {
        address: MirVReg,
        bytes: u64,
    },
    BoundsCheck {
        index: MirVReg,
        length: MirVReg,
    },
    Opaque {
        dest: MirVReg,
        name: String,
        def: Option<DefId>,
    },
    ReadEvent {
        dest: MirVReg,
        events: Vec<String>,
    },
    Select {
        dest: MirVReg,
        condition: MirVReg,
        then_value: MirVReg,
        else_value: MirVReg,
    },
    Prefetch {
        address: MirVReg,
        locality: u8,
    },
    VectorSimd {
        dest: MirVReg,
        kind: VectorSimdKind,
        left: MirVReg,
        right: MirVReg,
        ty: Ty,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VectorSimdKind {
    Max,
    SaturatingAdd,
    SaturatingSubtract,
    GaloisAdd,
    GaloisSubtract,
    Cmpeq,
    Movemask,
    ReduceMax,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MirTerminator {
    Goto(MirBlockId),
    Branch {
        condition: MirVReg,
        then_block: MirBlockId,
        else_block: MirBlockId,
    },
    Return(Option<MirVReg>),
    Unreachable,
}
