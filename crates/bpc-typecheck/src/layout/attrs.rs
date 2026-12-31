use crate::ty::Ty;
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use bpc_parser::ast::Attribute;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct StructAttrs {
    pub repr_c: bool,
    pub packed: bool,
    pub align: Option<u64>,
    pub field_size: Option<u64>,
    pub gpu_layout: bool,
}

fn apply_repr(
    attrs: &mut StructAttrs,
    attribute: &Attribute,
    file: &str,
    errors: &mut Vec<Diagnostic>,
) {
    let Some(raw) = attribute.arg.as_deref() else {
        bad_argument(
            errors,
            file,
            attribute.span,
            "#[repr(C)] expects `C` or align(N)",
        );
        return;
    };
    let mut saw_any = false;
    for part in raw.split(',') {
        let part = part.trim();
        if part == "C" {
            attrs.repr_c = true;
            saw_any = true;
        } else if let Some(inner) = part
            .strip_prefix("align(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            match inner.parse::<u64>() {
                Ok(value) if value.is_power_of_two() && (1..=4096).contains(&value) => {
                    attrs.align = Some(attrs.align.unwrap_or(1).max(value));
                    saw_any = true;
                }
                _ => {
                    bad_argument(
                        errors,
                        file,
                        attribute.span,
                        "repr align must be a power of two up to 4096",
                    );
                    return;
                }
            }
        } else {
            bad_argument(
                errors,
                file,
                attribute.span,
                "#[repr(C)] expects `C` or align(N)",
            );
            return;
        }
    }
    if !saw_any {
        bad_argument(
            errors,
            file,
            attribute.span,
            "#[repr(C)] expects `C` or align(N)",
        );
    }
}

pub fn parse_struct_attrs(
    attribs: &[Attribute],
    span: ByteSpan,
    file: &str,
    errors: &mut Vec<Diagnostic>,
) -> StructAttrs {
    let mut attrs = StructAttrs::default();
    let mut seen = BTreeSet::new();
    for attribute in attribs {
        let name = attribute.name.as_str();
        if name == "derive" {
            continue;
        }
        if !seen.insert(name.to_owned()) {
            duplicate(errors, file, attribute.span, name);
            continue;
        }
        match name {
            "repr" => apply_repr(&mut attrs, attribute, file, errors),
            "packed" => {
                if attribute.arg.is_some() {
                    bad_argument(errors, file, attribute.span, "#[packed] takes no argument");
                } else {
                    attrs.packed = true;
                }
            }
            "align" => attrs.align = parse_align(attribute, file, errors),
            "field" => attrs.field_size = parse_field_size(attribute, file, errors),
            "gpu_layout" => {
                if attribute.arg.is_some() {
                    bad_argument(
                        errors,
                        file,
                        attribute.span,
                        "#[gpu_layout] takes no argument",
                    );
                } else {
                    attrs.gpu_layout = true;
                }
            }
            other => unknown_attribute(errors, file, attribute.span, other),
        }
    }
    if attrs.packed && attrs.align.is_some() {
        push_error(
            errors,
            file,
            "E0321",
            "#[align] is not allowed on a packed struct".to_owned(),
            span,
            "remove #[align] or the #[packed] attribute",
        );
    }
    attrs
}

pub fn parse_field_attrs(
    attribs: &[Attribute],
    file: &str,
    errors: &mut Vec<Diagnostic>,
) -> StructAttrs {
    let mut attrs = StructAttrs::default();
    let mut seen = BTreeSet::new();
    for attribute in attribs {
        let name = attribute.name.as_str();
        if !seen.insert(name.to_owned()) {
            duplicate(errors, file, attribute.span, name);
            continue;
        }
        if name == "align" {
            attrs.align = parse_align(attribute, file, errors);
        } else {
            unknown_attribute(errors, file, attribute.span, name);
        }
    }
    attrs
}

fn parse_field_size(
    attribute: &Attribute,
    file: &str,
    errors: &mut Vec<Diagnostic>,
) -> Option<u64> {
    let Some(raw) = attribute.arg.as_deref() else {
        bad_argument(
            errors,
            file,
            attribute.span,
            "#[field] needs a byte size argument",
        );
        return None;
    };
    let Some(value) = parse_u64(raw) else {
        bad_argument(
            errors,
            file,
            attribute.span,
            "#[field] expects an integer byte count",
        );
        return None;
    };
    if value == 0 {
        push_error(
            errors,
            file,
            "E0323",
            "field view size must be positive".to_owned(),
            attribute.span,
            "declare the backing memory as Bytes<N> with N greater than zero",
        );
        return None;
    }
    Some(value)
}

fn parse_align(attribute: &Attribute, file: &str, errors: &mut Vec<Diagnostic>) -> Option<u64> {
    let Some(raw) = attribute.arg.as_deref() else {
        bad_argument(
            errors,
            file,
            attribute.span,
            "#[align(N)] needs a power-of-two argument",
        );
        return None;
    };
    let Some(value) = parse_u64(raw) else {
        bad_argument(
            errors,
            file,
            attribute.span,
            "#[align(N)] expects an integer argument",
        );
        return None;
    };
    if value == 0 || value > 4096 || !value.is_power_of_two() {
        push_error(
            errors,
            file,
            "E0321",
            format!("invalid alignment {value}: expected a power of two in 1..=4096"),
            attribute.span,
            "use a power of two such as 1, 2, 4, 8, 16 or 4096",
        );
        return None;
    }
    Some(value)
}

fn duplicate(errors: &mut Vec<Diagnostic>, file: &str, span: ByteSpan, name: &str) {
    push_error(
        errors,
        file,
        "E0320",
        format!("duplicate layout attribute `{name}`"),
        span,
        "keep only one attribute of each kind",
    );
}

fn bad_argument(errors: &mut Vec<Diagnostic>, file: &str, span: ByteSpan, help: &str) {
    push_error(
        errors,
        file,
        "E0320",
        "invalid layout attribute argument".to_owned(),
        span,
        help,
    );
}

fn unknown_attribute(errors: &mut Vec<Diagnostic>, file: &str, span: ByteSpan, name: &str) {
    push_error(
        errors,
        file,
        "E0320",
        format!("unknown layout attribute `{name}`"),
        span,
        "use #[repr(C)], #[packed] or #[align(N)]",
    );
}

pub fn push_error(
    errors: &mut Vec<Diagnostic>,
    file: &str,
    code: &str,
    message: String,
    span: ByteSpan,
    help: &str,
) {
    if let Ok(diagnostic) = Diagnostic::try_new(code, Severity::Error, Stage::Frontend, message) {
        errors.push(
            diagnostic
                .with_file(file.to_owned())
                .with_span(span)
                .with_help(help),
        );
    }
}
mod attrs_part1;
pub use self::attrs_part1::*;
