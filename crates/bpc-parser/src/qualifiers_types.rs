use crate::ast::TypeExpr;

pub fn alignment_of(ty: &TypeExpr) -> Option<u32> {
    let (align, inner) = aligned_parts(ty)?;
    let outer = u32::try_from(align).ok()?;
    Some(alignment_of(&inner).map_or(outer, |nested| outer.max(nested)))
}

pub fn aligned_parts(ty: &TypeExpr) -> Option<(u64, TypeExpr)> {
    let TypeExpr::Named(name) = ty else {
        return None;
    };
    let inner = generic_body(name, "Aligned").or_else(|| generic_body(name, "aligned"))?;
    let (align_text, rest) = split_top_level(inner)?;
    let align = align_text.trim().parse::<u64>().ok()?;
    if align == 0 || !align.is_power_of_two() || align > 4096 {
        return None;
    }
    let inner = TypeExpr::parse_text(rest.trim())?;
    Some((align, inner))
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct QualifierFlags {
    pub unique: bool,
    pub disjoint: bool,
}

impl QualifierFlags {
    #[must_use]
    pub fn merge(self, other: Self) -> Self {
        Self {
            unique: self.unique || other.unique,
            disjoint: self.disjoint || other.disjoint,
        }
    }
}

pub fn flags_of(ty: &TypeExpr) -> QualifierFlags {
    match ty {
        TypeExpr::Named(name) => named_flags(ty, name),
        TypeExpr::Array { element, .. } => flags_of(element),
        TypeExpr::Reference(inner)
        | TypeExpr::MutableReference(inner)
        | TypeExpr::Plastic(inner)
        | TypeExpr::Pointer(inner) => flags_of(inner),
        TypeExpr::Function { params, ret } => {
            let mut flags = flags_of(ret);
            for param in params {
                flags = flags.merge(flags_of(param));
            }
            flags
        }
        TypeExpr::Range { .. } => QualifierFlags::default(),
    }
}

fn named_flags(ty: &TypeExpr, name: &str) -> QualifierFlags {
    if let Some((_, inner)) = aligned_parts(ty) {
        return flags_of(&inner);
    }
    for base in ["Own", "Owned", "Unique"] {
        if let Some(flags) = wrapper_flags(name, base) {
            return flags.merge(QualifierFlags {
                unique: true,
                disjoint: false,
            });
        }
    }
    if let Some(flags) = wrapper_flags(name, "Disjoint") {
        return flags.merge(QualifierFlags {
            unique: false,
            disjoint: true,
        });
    }
    for base in ["Soa", "SoA"] {
        if let Some(flags) = wrapper_flags(name, base) {
            return flags;
        }
    }
    QualifierFlags::default()
}

fn wrapper_flags(name: &str, base: &str) -> Option<QualifierFlags> {
    let inner = generic_body(name, base)?;
    let parsed = TypeExpr::parse_text(inner.trim())?;
    Some(flags_of(&parsed))
}

pub fn wrapper_parts(ty: &TypeExpr) -> Option<(String, Option<String>, TypeExpr)> {
    let TypeExpr::Named(name) = ty else {
        return None;
    };
    for base in ["Aligned", "aligned"] {
        if let Some((align, inner)) = aligned_parts(ty) {
            return Some((base.to_owned(), Some(align.to_string()), inner));
        }
    }
    for base in ["Own", "Owned", "Unique", "Disjoint"] {
        if let Some(inner) = generic_body(name, base)
            && let Some(parsed) = TypeExpr::parse_text(inner.trim())
        {
            return Some((base.to_owned(), None, parsed));
        }
    }
    None
}

pub fn strip(ty: &TypeExpr) -> TypeExpr {
    match ty {
        TypeExpr::Named(name) => {
            if let Some((_, inner)) = aligned_parts(ty) {
                return strip(&inner);
            }
            for base in ["Disjoint", "Soa", "SoA", "Unique", "Owned", "Own"] {
                if let Some(inner) = generic_body(name, base)
                    && let Some(parsed) = TypeExpr::parse_text(inner.trim())
                {
                    return strip(&parsed);
                }
            }
            index_type(name).unwrap_or_else(|| ty.clone())
        }
        TypeExpr::Array { length, element } => TypeExpr::Array {
            length: length.clone(),
            element: Box::new(strip(element)),
        },
        TypeExpr::Reference(inner) => TypeExpr::Reference(Box::new(strip(inner))),
        TypeExpr::MutableReference(inner) => TypeExpr::MutableReference(Box::new(strip(inner))),
        TypeExpr::Plastic(inner) => TypeExpr::Plastic(Box::new(strip(inner))),
        TypeExpr::Pointer(inner) => TypeExpr::Pointer(Box::new(strip(inner))),
        TypeExpr::Function { params, ret } => TypeExpr::Function {
            params: params.iter().map(strip).collect(),
            ret: Box::new(strip(ret)),
        },
        TypeExpr::Range { .. } => ty.clone(),
    }
}

fn index_type(name: &str) -> Option<TypeExpr> {
    let inner = generic_body(name, "Idx")
        .or_else(|| generic_body(name, "Index"))?
        .trim();
    let mapped = match inner {
        "8" | "u8" => "u8",
        "16" | "u16" => "u16",
        "32" | "u32" => "u32",
        "64" | "u64" => "u64",
        _ => return None,
    };
    Some(TypeExpr::Named(mapped.to_owned()))
}

fn generic_body<'a>(name: &'a str, base: &str) -> Option<&'a str> {
    let rest = name.strip_prefix(base)?.trim_start();
    rest.strip_prefix('<')?.strip_suffix('>')
}

fn split_top_level(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0_i32;
    for (index, ch) in text.char_indices() {
        match ch {
            '<' | '[' | '(' => depth += 1,
            '>' | ']' | ')' => depth -= 1,
            ',' if depth == 0 => return Some((&text[..index], &text[index + 1..])),
            _ => {}
        }
    }
    None
}
