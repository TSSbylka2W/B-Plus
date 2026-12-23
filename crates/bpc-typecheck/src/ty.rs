use crate::vector_element::VectorElement;
use crate::vector_ty::builtin_type;
use bpc_parser::ast::TypeExpr;
use bpc_resolver::{DefId, Resolution};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum IntKind {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    BeU16,
    BeU32,
    BeU64,
}

impl IntKind {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "i8" => Some(Self::I8),
            "i16" => Some(Self::I16),
            "i32" => Some(Self::I32),
            "i64" => Some(Self::I64),
            "u8" => Some(Self::U8),
            "u16" => Some(Self::U16),
            "u32" => Some(Self::U32),
            "u64" => Some(Self::U64),
            "be_u16" => Some(Self::BeU16),
            "be_u32" => Some(Self::BeU32),
            "be_u64" => Some(Self::BeU64),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::I8 => "i8",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::BeU16 => "be_u16",
            Self::BeU32 => "be_u32",
            Self::BeU64 => "be_u64",
        }
    }

    pub const fn bits(self) -> u32 {
        match self {
            Self::I8 | Self::U8 => 8,
            Self::I16 | Self::U16 | Self::BeU16 => 16,
            Self::I32 | Self::U32 | Self::BeU32 => 32,
            Self::I64 | Self::U64 | Self::BeU64 => 64,
        }
    }

    pub const fn size(self) -> u64 {
        (self.bits() / 8) as u64
    }

    pub const fn is_signed(self) -> bool {
        matches!(self, Self::I8 | Self::I16 | Self::I32 | Self::I64)
    }

    pub const fn is_big_endian(self) -> bool {
        matches!(self, Self::BeU16 | Self::BeU32 | Self::BeU64)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Ty {
    Int(IntKind),
    F32,
    F64,
    Bool,
    String,
    Void,
    Any,
    Never,
    Array {
        length: Option<u64>,
        element: Box<Self>,
    },
    Vector {
        element: VectorElement,
        lanes: u8,
    },
    Ref(Box<Self>),
    MutRef(Box<Self>),
    Ptr(Box<Self>),
    Null,
    Named(DefId),
    Fn {
        params: Vec<Self>,
        ret: Box<Self>,
    },
}

impl Ty {
    pub const fn is_integer(&self) -> bool {
        matches!(self, Self::Int(_))
    }

    pub const fn is_float_vector(&self) -> bool {
        matches!(
            self,
            Self::Vector { element, .. } if element.is_float()
        )
    }

    pub const fn is_integer_vector(&self) -> bool {
        matches!(
            self,
            Self::Vector { element, .. } if element.int_kind().is_some()
        )
    }

    pub const fn is_numeric(&self) -> bool {
        matches!(self, Self::Int(_) | Self::F32 | Self::F64)
    }

    pub const fn is_float(&self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }

    pub const fn is_scalar(&self) -> bool {
        matches!(
            self,
            Self::Int(_) | Self::F32 | Self::F64 | Self::Bool | Self::String
        )
    }

    pub const fn scalar_size(&self) -> Option<u64> {
        match self {
            Self::Int(kind) => Some(kind.size()),
            Self::F32 => Some(4),
            Self::Bool => Some(1),
            Self::F64
            | Self::String
            | Self::Ref(_)
            | Self::MutRef(_)
            | Self::Ptr(_)
            | Self::Null
            | Self::Named(_)
            | Self::Fn { .. }
            | Self::Any => Some(8),
            Self::Void | Self::Never | Self::Array { .. } | Self::Vector { .. } => None,
        }
    }

    pub const fn scalar_is_signed(&self) -> bool {
        match self {
            Self::Int(kind) => kind.is_signed(),
            _ => false,
        }
    }

    pub const fn is_big_endian(&self) -> bool {
        match self {
            Self::Int(kind) => kind.is_big_endian(),
            _ => false,
        }
    }

    pub const fn is_pointer(&self) -> bool {
        matches!(self, Self::Ptr(_) | Self::Null)
    }

    pub fn compatible_with(&self, actual: &Self) -> bool {
        if matches!(self, Self::Any | Self::Never) || matches!(actual, Self::Any | Self::Never) {
            return true;
        }
        match (self, actual) {
            (Self::Null, Self::Null | Self::Ptr(_)) | (Self::Ptr(_), Self::Null) => true,
            _ => self == actual,
        }
    }

    pub fn coerces_from_array(&self, actual: &Self) -> bool {
        matches!(
            (self, actual),
            (
                Self::Array {
                    length: None,
                    element: expected,
                },
                Self::Array {
                    length: Some(_),
                    element: actual_element,
                },
            ) if expected.compatible_with(actual_element)
        )
    }
}

pub fn resolve_type(ty: &TypeExpr, resolution: &Resolution) -> Ty {
    match ty {
        TypeExpr::Named(name) => crate::qualifiers::resolve_qualified(name, resolution)
            .unwrap_or_else(|| resolve_named_type(name, resolution)),
        TypeExpr::Range { base, .. } => resolve_named_type(base, resolution),
        TypeExpr::Array { length, element } => Ty::Array {
            length: length.as_deref().and_then(|text| text.parse::<u64>().ok()),
            element: Box::new(resolve_type(element, resolution)),
        },
        TypeExpr::Reference(inner) => Ty::Ref(Box::new(resolve_type(inner, resolution))),
        TypeExpr::MutableReference(inner) | TypeExpr::Plastic(inner) => {
            Ty::MutRef(Box::new(resolve_type(inner, resolution)))
        }
        TypeExpr::Pointer(inner) => Ty::Ptr(Box::new(resolve_type(inner, resolution))),
        TypeExpr::Function { params, ret } => Ty::Fn {
            params: params
                .iter()
                .map(|param| resolve_type(param, resolution))
                .collect(),
            ret: Box::new(resolve_type(ret, resolution)),
        },
    }
}

fn resolve_named_type(name: &str, resolution: &Resolution) -> Ty {
    if let Some(builtin) = builtin_type(name) {
        return builtin;
    }
    if let Some(kind) = IntKind::from_name(name) {
        return Ty::Int(kind);
    }
    match name {
        "f32" => Ty::F32,
        "f64" => Ty::F64,
        "bool" => Ty::Bool,
        "string" => Ty::String,
        "void" => Ty::Void,
        "any" | "Self" => Ty::Any,
        _ => resolve_user_type(name, resolution),
    }
}

fn resolve_user_type(name: &str, resolution: &Resolution) -> Ty {
    let root = name.split("::").next().map_or(name, |root| root);
    if let Some(def_id) = resolution.lookup_from_root(root)
        && resolution
            .def(def_id)
            .is_some_and(|def| def.kind().is_type())
    {
        return Ty::Named(def_id);
    }
    Ty::Any
}

pub fn ty_display(ty: &Ty, resolution: &Resolution) -> String {
    match ty {
        Ty::Int(kind) => kind.name().to_owned(),
        Ty::F32 => "f32".to_owned(),
        Ty::F64 => "f64".to_owned(),
        Ty::Bool => "bool".to_owned(),
        Ty::String => "string".to_owned(),
        Ty::Void => "void".to_owned(),
        Ty::Any => "any".to_owned(),
        Ty::Never => "never".to_owned(),
        Ty::Array { length, element } => {
            let size = length.map_or_else(String::new, |value| value.to_string());
            format!("[{size}]{}", ty_display(element, resolution))
        }
        Ty::Vector { element, lanes } => format!("{}x{}", element.name(), lanes),
        Ty::Ref(inner) => format!("&{}", ty_display(inner, resolution)),
        Ty::MutRef(inner) => format!("&mut {}", ty_display(inner, resolution)),
        Ty::Ptr(inner) => format!("*{}", ty_display(inner, resolution)),
        Ty::Null => "null".to_owned(),
        Ty::Named(def_id) => resolution
            .def(*def_id)
            .map_or_else(|| "?".to_owned(), |def| def.name().to_owned()),
        Ty::Fn { params, ret } => {
            let params: Vec<String> = params
                .iter()
                .map(|param| ty_display(param, resolution))
                .collect();
            format!(
                "fn({}) -> {}",
                params.join(", "),
                ty_display(ret, resolution)
            )
        }
    }
}
