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

pub(crate) fn param_decl(ty: &Ty, index: usize) -> String {
    let ptx = match ty {
        Ty::F32 => ".f32",
        Ty::F64 => ".f64",
        Ty::Int(IntKind::I64 | IntKind::U64 | IntKind::BeU64) => ".u64",
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::String | Ty::Null => ".u64",
        _ => ".u32",
    };
    format!(".param {ptx} p_arg_{index}")
}

pub(crate) fn param_load(ty: &Ty, index: usize, target: &str) -> String {
    let op = match ty {
        Ty::F32 => "ld.param.f32",
        Ty::F64 => "ld.param.f64",
        Ty::Int(IntKind::I64 | IntKind::U64 | IntKind::BeU64) => "ld.param.u64",
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::String | Ty::Null => "ld.param.u64",
        _ => "ld.param.u32",
    };
    format!("    {op} {target}, [p_arg_{index}];\n")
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
