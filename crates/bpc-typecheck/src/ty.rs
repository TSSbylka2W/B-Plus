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
        }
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
    Ref(Box<Self>),
    MutRef(Box<Self>),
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

    pub fn compatible_with(&self, actual: &Self) -> bool {
        if matches!(self, Self::Any | Self::Never) || matches!(actual, Self::Any | Self::Never) {
            return true;
        }
        self == actual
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
        Ty::Ref(inner) => format!("&{}", ty_display(inner, resolution)),
        Ty::MutRef(inner) => format!("&mut {}", ty_display(inner, resolution)),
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
