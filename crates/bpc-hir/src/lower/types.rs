use bpc_parser::ast::TypeExpr;
use bpc_resolver::Resolution;
use bpc_typecheck::{IntKind, Ty};

pub fn resolve_type(ty: &TypeExpr, resolution: &Resolution) -> Ty {
    match ty {
        TypeExpr::Named(name) => resolve_named(name, resolution),
        TypeExpr::Array { length, element } => Ty::Array {
            length: *length,
            element: Box::new(resolve_type(element, resolution)),
        },
        TypeExpr::Reference(inner) => Ty::Ref(Box::new(resolve_type(inner, resolution))),
        TypeExpr::MutableReference(inner) => Ty::MutRef(Box::new(resolve_type(inner, resolution))),
        TypeExpr::Pointer(inner) => Ty::Ptr(Box::new(resolve_type(inner, resolution))),
    }
}

fn resolve_named(name: &str, resolution: &Resolution) -> Ty {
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
