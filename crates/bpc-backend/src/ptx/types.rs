use bpc_mir::MirFunction;
use bpc_typecheck::{IntKind, Ty};

pub(crate) fn is_64(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::F64
            | Ty::Int(IntKind::I64 | IntKind::U64 | IntKind::BeU64)
            | Ty::Ptr(_)
            | Ty::Ref(_)
            | Ty::MutRef(_)
            | Ty::String
            | Ty::Null
    )
}

pub(crate) fn reg(ty: &Ty, index: usize) -> String {
    match ty {
        Ty::F32 => format!("%f{index}"),
        Ty::F64 => format!("%fd{index}"),
        Ty::Bool => format!("%r{index}"),
        Ty::Int(IntKind::I64 | IntKind::U64 | IntKind::BeU64) => format!("%rd{index}"),
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::String | Ty::Null => {
            format!("%rd{index}")
        }
        _ => format!("%r{index}"),
    }
}

pub(crate) fn vreg_ty(function: &MirFunction, vreg: bpc_mir::MirVReg) -> Ty {
    function
        .vregs
        .get(vreg.index())
        .map_or(Ty::Int(IntKind::I64), |info| info.ty.clone())
}

pub(crate) fn is_pointer(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::String | Ty::Null
    )
}

pub(crate) fn int_kind(ty: &Ty) -> Option<IntKind> {
    match ty {
        Ty::Int(kind) => Some(*kind),
        _ => None,
    }
}

pub(crate) fn signed(kind: IntKind) -> bool {
    matches!(
        kind,
        IntKind::I8 | IntKind::I16 | IntKind::I32 | IntKind::I64
    )
}
