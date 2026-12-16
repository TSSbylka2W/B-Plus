use crate::expr::HirExpr;
use crate::ids::{EnumId, FunctionId, GlobalId, LocalId, StateId, StructId};
use crate::stmt::{HirBlock, HirStmt};
use bpc_diagnostics::ByteSpan;
use bpc_resolver::DefId;
use bpc_typecheck::{LayoutEngine, Ty};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirProgram {
    pub structs: Vec<HirStruct>,
    pub enums: Vec<HirEnum>,
    pub functions: Vec<HirFunction>,
    pub globals: Vec<HirGlobal>,
    pub states: Vec<HirState>,
    pub entries: Vec<HirEntry>,
    pub fires: Vec<HirFire>,
    pub pipelines: Vec<HirPipeline>,
    pub layouts: LayoutEngine,
}

impl HirProgram {
    pub fn function(&self, id: FunctionId) -> Option<&HirFunction> {
        self.functions.get(id.index())
    }

    pub fn global(&self, id: GlobalId) -> Option<&HirGlobal> {
        self.globals.get(id.index())
    }

    pub fn local(function: &HirFunction, id: LocalId) -> Option<&HirLocal> {
        function.locals.get(id.index())
    }

    pub fn struct_item(&self, id: StructId) -> Option<&HirStruct> {
        self.structs.get(id.index())
    }

    pub fn enum_item(&self, id: EnumId) -> Option<&HirEnum> {
        self.enums.get(id.index())
    }

    pub fn state(&self, id: StateId) -> Option<&HirState> {
        self.states.get(id.index())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirStruct {
    pub id: StructId,
    pub def: DefId,
    pub name: String,
    pub fields: Vec<HirField>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirField {
    pub name: String,
    pub ty: Ty,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirEnum {
    pub id: EnumId,
    pub def: DefId,
    pub name: String,
    pub variants: Vec<HirVariant>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirVariant {
    pub name: String,
    pub def: DefId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuiltinFunction {
    Print,
    PrintI64,
    Len,
}

impl BuiltinFunction {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "print" => Some(Self::Print),
            "print_i64" => Some(Self::PrintI64),
            "len" => Some(Self::Len),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Print => "print",
            Self::PrintI64 => "print_i64",
            Self::Len => "len",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HirFunctionKind {
    Builtin(BuiltinFunction),
    User,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirFunction {
    pub id: FunctionId,
    pub def: DefId,
    pub name: String,
    pub kind: HirFunctionKind,
    pub params: Vec<LocalId>,
    pub return_type: Ty,
    pub locals: Vec<HirLocal>,
    pub body: HirBlock,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirLocal {
    pub id: LocalId,
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirGlobal {
    pub id: GlobalId,
    pub def: DefId,
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub init: Option<HirExpr>,
    pub locals: Vec<HirLocal>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirState {
    pub id: StateId,
    pub def: DefId,
    pub name: String,
    pub variables: Vec<GlobalId>,
    pub entries: Vec<HirBlock>,
    pub exits: Vec<HirBlock>,
    pub transitions: Vec<HirTransition>,
    pub locals: Vec<HirLocal>,
    pub span: ByteSpan,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HirStateTarget {
    SelfState,
    State(StateId),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirTransition {
    pub event: String,
    pub event_def: Option<DefId>,
    pub guard: Option<HirExpr>,
    pub target: HirStateTarget,
    pub body: Option<HirBlock>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirEntry {
    pub def: DefId,
    pub name: String,
    pub body: HirBlock,
    pub locals: Vec<HirLocal>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirFire {
    pub event: String,
    pub event_def: Option<DefId>,
    pub args: Vec<HirExpr>,
    pub locals: Vec<HirLocal>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirPipeline {
    pub def: DefId,
    pub name: String,
    pub resources: Vec<HirPipelineResource>,
    pub passes: Vec<HirPipelinePass>,
    pub locals: Vec<HirLocal>,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirPipelineResource {
    pub name: String,
    pub statements: Vec<HirStmt>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirPipelinePass {
    pub name: String,
    pub statements: Vec<HirStmt>,
}
