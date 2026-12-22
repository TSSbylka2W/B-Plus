use crate::ty::{IntKind, Ty};
use bpc_parser::ast::TypeExpr;
use bpc_resolver::Resolution;

pub fn resolve_qualified(name: &str, resolution: &Resolution) -> Option<Ty> {
    let (base, inner) = split_generic(name)?;
    match base {
        "Aligned" | "aligned" => {
            let (align, rest) = split_top_level(inner)?;
            align.trim().parse::<u64>().ok()?;
            let ty = TypeExpr::parse_text(rest.trim())?;
            Some(super::ty::resolve_type(&ty, resolution))
        }
        "Disjoint" | "Unique" | "Own" | "Owned" | "Soa" | "SoA" => {
            let ty = TypeExpr::parse_text(inner.trim())?;
            Some(super::ty::resolve_type(&ty, resolution))
        }
        "Idx" | "Index" => index_kind(inner.trim()).map(Ty::Int),
        _ => None,
    }
}

fn index_kind(text: &str) -> Option<IntKind> {
    match text {
        "8" | "u8" => Some(IntKind::U8),
        "16" | "u16" => Some(IntKind::U16),
        "32" | "u32" => Some(IntKind::U32),
        "64" | "u64" => Some(IntKind::U64),
        _ => None,
    }
}

fn split_generic(name: &str) -> Option<(&str, &str)> {
    let open = name.find('<')?;
    let rest = name.get(open + 1..)?.strip_suffix('>')?;
    Some((name.get(..open)?.trim(), rest))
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
