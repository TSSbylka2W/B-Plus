use crate::ty::{IntKind, Ty};

impl Ty {
    pub const fn is_vector(&self) -> bool {
        matches!(self, Self::Vector { .. })
    }

    pub fn vector_parts(&self) -> Option<(IntKind, u8)> {
        match self {
            Self::Vector { element, lanes } => Some((*element, *lanes)),
            _ => None,
        }
    }

    pub fn vector_bytes(&self) -> Option<u64> {
        let (element, lanes) = self.vector_parts()?;
        u64::from(lanes).checked_mul(element.size())
    }

    pub fn fixed_bytes(&self) -> Option<u64> {
        match self {
            Self::Vector { .. } => self.vector_bytes(),
            Self::Int(kind) => Some(kind.size()),
            Self::F32 => Some(4),
            Self::F64 => Some(8),
            Self::Bool => Some(1),
            Self::Array {
                length: Some(count),
                element,
            } => element.fixed_bytes()?.checked_mul(*count),
            _ => None,
        }
    }
}

pub fn vector_type(name: &str) -> Option<Ty> {
    let (base, count) = name.split_once('x')?;
    let element = IntKind::from_name(base)?;
    if element.is_big_endian() {
        return None;
    }
    let lanes: u8 = count.parse().ok()?;
    let bytes = u64::from(lanes).checked_mul(element.size())?;
    if bytes != 16 && bytes != 32 {
        return None;
    }
    Some(Ty::Vector { element, lanes })
}
