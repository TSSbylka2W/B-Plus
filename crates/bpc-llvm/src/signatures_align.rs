use bpc_typecheck::Ty;

pub fn is_slice(ty: &Ty) -> bool {
    matches!(ty, Ty::Ref(_) | Ty::MutRef(_)) || matches!(ty, Ty::Array { length: None, .. })
}

pub fn pointee_align(ty: &Ty) -> Option<u64> {
    match ty {
        Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Ptr(inner) => type_align(inner),
        _ => None,
    }
}

fn type_align(ty: &Ty) -> Option<u64> {
    match ty {
        Ty::Bool => Some(1),
        Ty::Int(kind) => Some(kind.size().min(8)),
        Ty::F32 => Some(4),
        Ty::F64 | Ty::Ref(_) | Ty::MutRef(_) | Ty::Ptr(_) => Some(8),
        Ty::Array { element, .. } => type_align(element),
        _ => None,
    }
}

pub fn pointee_bytes(ty: &Ty) -> Option<u64> {
    match ty {
        Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Ptr(inner) => inner.fixed_bytes(),
        Ty::Array { .. } | Ty::Vector { .. } => ty.fixed_bytes(),
        _ => None,
    }
}
