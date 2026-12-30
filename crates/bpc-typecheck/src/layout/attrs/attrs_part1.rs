use super::Ty;
pub fn base_layout(ty: &Ty) -> (u64, u64) {
    match ty {
        Ty::Int(kind) => (kind.size(), kind.size()),
        Ty::F32 => (4, 4),
        Ty::Bool => (1, 1),
        Ty::Vector { element, lanes } => (u64::from(*lanes).saturating_mul(element.size()), 16),
        Ty::F64
        | Ty::String
        | Ty::Ref(_)
        | Ty::MutRef(_)
        | Ty::Ptr(_)
        | Ty::Null
        | Ty::Fn { .. }
        | Ty::Any
        | Ty::Named(_) => (8, 8),
        Ty::Void | Ty::Never => (0, 1),
        Ty::Array {
            length: None,
            element: _,
        } => (16, 8),
        Ty::Array {
            length: Some(count),
            element,
        } => {
            let (size, align) = base_layout(element);
            (size.saturating_mul(*count), align)
        }
    }
}

pub fn align_up(value: u64, align: u64) -> Option<u64> {
    if align <= 1 {
        return Some(value);
    }
    let mask = align - 1;
    value.checked_add(mask).map(|sum| sum & !mask)
}

pub fn parse_u64(raw: &str) -> Option<u64> {
    let cleaned: String = raw.chars().filter(|ch| *ch != '_').collect();
    let (radix, digits) = match cleaned.get(..2).map(str::to_ascii_lowercase).as_deref() {
        Some("0x") => (16, cleaned.get(2..)?),
        Some("0b") => (2, cleaned.get(2..)?),
        Some("0o") => (8, cleaned.get(2..)?),
        _ => (10, cleaned.as_str()),
    };
    u64::from_str_radix(digits, radix).ok()
}
