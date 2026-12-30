use super::{Ty, Resolution};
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
