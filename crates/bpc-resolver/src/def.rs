use crate::ids::DefId;
use bpc_diagnostics::ByteSpan;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DefKind {
    BuiltinFunction,
    Function,
    StructType,
    EnumType,
    EnumVariant,
    Field,
    StateType,
    StateVariable,
    Entry,
    Pipeline,
    PipelineResource,
    PipelinePass,
    PipelineSymbol,
    Event,
    Parameter,
    Local,
    Global,
    Const,
}

impl DefKind {
    #[must_use]
    pub const fn is_type(self) -> bool {
        matches!(self, Self::StructType | Self::EnumType | Self::StateType)
    }

    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::BuiltinFunction | Self::Function => "function",
            Self::StructType => "struct",
            Self::EnumType => "enum",
            Self::EnumVariant => "enum variant",
            Self::Field => "field",
            Self::StateType => "state",
            Self::StateVariable | Self::Local => "variable",
            Self::Parameter => "parameter",
            Self::Entry => "entry",
            Self::Pipeline => "pipeline",
            Self::PipelineResource => "resource",
            Self::PipelinePass => "pass",
            Self::PipelineSymbol => "pipeline symbol",
            Self::Event => "event",
            Self::Global => "global",
            Self::Const => "constant",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Def {
    id: DefId,
    kind: DefKind,
    name: String,
    span: ByteSpan,
    owner: Option<DefId>,
}

impl Def {
    pub(crate) fn new(
        id: DefId,
        kind: DefKind,
        name: String,
        span: ByteSpan,
        owner: Option<DefId>,
    ) -> Self {
        Self {
            id,
            kind,
            name,
            span,
            owner,
        }
    }

    #[must_use]
    pub const fn id(&self) -> DefId {
        self.id
    }

    #[must_use]
    pub const fn kind(&self) -> DefKind {
        self.kind
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub const fn span(&self) -> ByteSpan {
        self.span
    }

    #[must_use]
    pub const fn owner(&self) -> Option<DefId> {
        self.owner
    }
}
