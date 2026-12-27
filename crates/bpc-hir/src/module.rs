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
    pub providers: bpc_services::ProviderPlan,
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
    pub fields: Vec<Ty>,
}

pub use crate::builtins::{BuiltinFunction, SYSTEM_BUILTINS};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AlgebraMode {
    #[default]
    None,
    Tropical,
    Galois,
}

impl AlgebraMode {
    pub fn from_attribute(arg: Option<&str>) -> Self {
        match arg.map(str::trim) {
            Some("tropical") => Self::Tropical,
            Some("galois") => Self::Galois,
            _ => Self::None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NeuroFlags {
    bits: u8,
}

impl NeuroFlags {
    pub const NONE: Self = Self { bits: 0 };
    const NEURO: u8 = 1;
    const PLASTIC: u8 = 2;
    const GPU: u8 = 4;
    const GPU_PERSISTENT: u8 = 8;

    pub const fn from_bools(neuro: bool, plastic: bool) -> Self {
        let mut bits = 0_u8;
        if neuro {
            bits |= Self::NEURO;
        }
        if plastic {
            bits |= Self::PLASTIC;
        }
        Self { bits }
    }

    #[must_use]
    pub const fn with_gpu(self, gpu: bool, persistent: bool) -> Self {
        let mut bits = self.bits;
        if gpu {
            bits |= Self::GPU;
        }
        if persistent {
            bits |= Self::GPU_PERSISTENT;
        }
        Self { bits }
    }

    pub const fn neuro(self) -> bool {
        self.bits & Self::NEURO != 0
    }

    pub const fn plastic(self) -> bool {
        self.bits & Self::PLASTIC != 0
    }

    pub const fn gpu(self) -> bool {
        self.bits & Self::GPU != 0
    }

    pub const fn gpu_persistent(self) -> bool {
        self.bits & Self::GPU_PERSISTENT != 0
    }

    pub const fn saturating(self) -> bool {
        self.neuro() || self.plastic()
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
    pub param_ranges: Vec<Option<(i64, i64)>>,
    pub param_min_lengths: Vec<Option<u64>>,
    pub return_range: Option<(i64, i64)>,
    pub total: bool,
    pub secret: bool,
    pub algebra: AlgebraMode,
    pub neuro_flags: NeuroFlags,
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
    pub align: u32,
    pub unique: bool,
    pub disjoint: bool,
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
    pub timeout: Option<HirExpr>,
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
