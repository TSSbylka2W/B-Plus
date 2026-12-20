use crate::ty::IntKind;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum VectorElement {
    Int(IntKind),
    F32,
    F64,
}

impl From<IntKind> for VectorElement {
    fn from(kind: IntKind) -> Self {
        Self::Int(kind)
    }
}

impl VectorElement {
    pub fn from_name(name: &str) -> Option<Self> {
        if let Some(kind) = IntKind::from_name(name) {
            return Some(Self::Int(kind));
        }
        match name {
            "f32" => Some(Self::F32),
            "f64" => Some(Self::F64),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Int(kind) => kind.name(),
            Self::F32 => "f32",
            Self::F64 => "f64",
        }
    }

    pub const fn size(self) -> u64 {
        match self {
            Self::Int(kind) => kind.size(),
            Self::F32 => 4,
            Self::F64 => 8,
        }
    }

    pub const fn is_float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }

    pub const fn int_kind(self) -> Option<IntKind> {
        match self {
            Self::Int(kind) => Some(kind),
            Self::F32 | Self::F64 => None,
        }
    }
}
