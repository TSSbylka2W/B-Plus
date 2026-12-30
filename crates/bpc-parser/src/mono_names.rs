use crate::ast::TypeExpr;

pub fn split_generic(name: &str) -> Option<(String, Vec<String>)> {
    let start = name.find('<')?;
    let inner = name.get(start + 1..)?.strip_suffix('>')?;
    Some((name.get(..start)?.to_owned(), split_top_args(inner)))
}

pub fn is_builtin_generic_type(base: &str, args: &[String]) -> bool {
    if base == "Arena" || base == "arena" {
        return is_builtin_arena_args(args);
    }
    if base == "Simd" {
        return args.len() == 2 && !args[0].is_empty() && is_builtin_arena_args(&args[1..]);
    }
    matches!(base, "Bytes" | "BitPlane") && is_builtin_arena_args(args)
}

pub fn is_builtin_arena_args(args: &[String]) -> bool {
    args.len() == 1 && {
        let digits = args[0].replace('_', "");
        !digits.is_empty() && digits.chars().all(|ch| ch.is_ascii_digit())
    }
}

pub fn split_turbofish(name: &str) -> Option<(String, Vec<String>)> {
    let start = name.find("::<")?;
    let inner = name.get(start + 3..)?.strip_suffix('>')?;
    Some((name.get(..start)?.to_owned(), split_top_args(inner)))
}

fn split_top_args(inner: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut depth = 0_i32;
    let mut start = 0_usize;
    for (index, ch) in inner.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => depth -= 1,
            ',' if depth == 0 => {
                args.push(inner.get(start..index).unwrap_or("").trim().to_owned());
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    let last = inner.get(start..).unwrap_or("").trim();
    if !last.is_empty() {
        args.push(last.to_owned());
    }
    args
}

fn sanitize(text: &str) -> String {
    text.chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect()
}

pub fn mangle_named(base: &str, args: &[String]) -> String {
    let parts: Vec<String> = args
        .iter()
        .map(|text| {
            TypeExpr::parse_text(text).map_or_else(|| sanitize(text), |ty| mangle_type(&ty))
        })
        .collect();
    format!("{}__{}", sanitize(base), parts.join("_"))
}

fn mangle_type(ty: &TypeExpr) -> String {
    match ty {
        TypeExpr::Named(name) => match split_generic(name) {
            Some((base, args)) => mangle_named(&base, &args),
            None => sanitize(name),
        },
        TypeExpr::Range { base, lo, hi } => {
            let range = sanitize(&format!("{}_{}", lo.render(), hi.render()));
            format!("range_{}_{}", sanitize(base), range)
        }
        TypeExpr::Pointer(inner) => format!("ptr_{}", mangle_type(inner)),
        TypeExpr::Reference(inner) => format!("ref_{}", mangle_type(inner)),
        TypeExpr::MutableReference(inner) => format!("mut_{}", mangle_type(inner)),
        TypeExpr::Plastic(inner) => format!("plastic_{}", mangle_type(inner)),
        TypeExpr::Array { length, element } => {
            let size = length.as_deref().map_or_else(|| "d".to_owned(), sanitize);
            format!("arr{size}_{}", mangle_type(element))
        }
        TypeExpr::Function { params, ret } => {
            let params: Vec<String> = params.iter().map(mangle_type).collect();
            format!("fn_{}_{}", params.join("_"), mangle_type(ret))
        }
    }
}
