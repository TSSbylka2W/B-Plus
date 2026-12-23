use bpc_parser::ast::TypeExpr;
use bpc_resolver::Resolution;
use bpc_typecheck::{IntKind, Ty};

pub fn range_bounds(ty: &TypeExpr) -> Option<(i64, i64)> {
    let TypeExpr::Range { lo, hi, .. } = ty else {
        return None;
    };
    let lo = i64::try_from(lo.as_const()?).ok()?;
    let hi = i64::try_from(hi.as_const()?.checked_sub(1)?).ok()?;
    (lo <= hi).then_some((lo, hi))
}

pub fn resolve_type(ty: &TypeExpr, resolution: &Resolution) -> Ty {
    let stripped = bpc_parser::strip_qualifiers(ty);
    resolve_stripped(&stripped, resolution)
}

fn resolve_stripped(ty: &TypeExpr, resolution: &Resolution) -> Ty {
    match ty {
        TypeExpr::Named(name) => resolve_named(name, resolution),
        TypeExpr::Range { base, .. } => resolve_named(base, resolution),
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

fn resolve_named(name: &str, resolution: &Resolution) -> Ty {
    if let Some(builtin) = bpc_typecheck::builtin_type(name) {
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
        _ => resolve_user(name, resolution),
    }
}

fn resolve_user(name: &str, resolution: &Resolution) -> Ty {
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
