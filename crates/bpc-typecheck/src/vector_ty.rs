use crate::ty::{IntKind, Ty};

use crate::vector_element::VectorElement;

impl Ty {
    pub const fn is_vector(&self) -> bool {
        matches!(self, Self::Vector { .. })
    }

    pub fn vector_parts(&self) -> Option<(VectorElement, u8)> {
        match self {
            Self::Vector { element, lanes } => Some((*element, *lanes)),
            _ => None,
        }
    }

    pub fn vector_int_parts(&self) -> Option<(IntKind, u8)> {
        let (element, lanes) = self.vector_parts()?;
        Some((element.int_kind()?, lanes))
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

pub fn builtin_type(name: &str) -> Option<Ty> {
    if let Some(vector) = vector_type(name) {
        return Some(vector);
    }
    if let Some(count) = generic_arg(name, "Bytes") {
        return Some(Ty::Array {
            length: Some(count),
            element: Box::new(Ty::Int(IntKind::U8)),
        });
    }
    if let Some(bits) = generic_arg(name, "BitPlane") {
        return bitplane_type(bits);
    }
    None
}

fn generic_arg(name: &str, base: &str) -> Option<u64> {
    let inner = name
        .strip_prefix(base)?
        .strip_prefix('<')?
        .strip_suffix('>')?;
    let value = inner.parse::<u64>().ok()?;
    (value > 0).then_some(value)
}

fn bitplane_type(bits: u64) -> Option<Ty> {
    if !bits.is_multiple_of(8) {
        return None;
    }
    match bits / 8 {
        1 => Some(Ty::Int(IntKind::U8)),
        2 => Some(Ty::Int(IntKind::U16)),
        4 => Some(Ty::Int(IntKind::U32)),
        8 => Some(Ty::Int(IntKind::U64)),
        16 => Some(Ty::Vector {
            element: IntKind::U8.into(),
            lanes: 16,
        }),
        32 => Some(Ty::Vector {
            element: IntKind::U8.into(),
            lanes: 32,
        }),
        _ => None,
    }
}

pub fn valid_vector_lanes(lanes: u8, element: VectorElement) -> bool {
    if lanes == 0 || lanes > 64 {
        return false;
    }
    u64::from(lanes)
        .checked_mul(element.size())
        .is_some_and(|bytes| bytes > 0 && bytes <= 256)
}

fn simd_type(name: &str) -> Option<Ty> {
    let inner = name.strip_prefix("Simd<")?.strip_suffix('>')?;
    let (base, count) = inner.split_once(',')?;
    let element = VectorElement::from_name(base.trim())?;
    if element.int_kind().is_some_and(IntKind::is_big_endian) {
        return None;
    }
    let lanes: u8 = count.trim().parse().ok()?;
    valid_vector_lanes(lanes, element).then_some(Ty::Vector { element, lanes })
}

pub fn vector_type(name: &str) -> Option<Ty> {
    if let Some(simd) = simd_type(name) {
        return Some(simd);
    }
    let (base, count) = name.split_once('x')?;
    let element = VectorElement::from_name(base)?;
    if element.int_kind().is_some_and(IntKind::is_big_endian) {
        return None;
    }
    let lanes: u8 = count.parse().ok()?;
    valid_vector_lanes(lanes, element).then_some(Ty::Vector { element, lanes })
}
