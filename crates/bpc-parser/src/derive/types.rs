use crate::ast::{Attribute, FieldDef, Item, ItemKind, TypeExpr};
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) enum Derive {
    Clone,
    Eq,
    Debug,
}

impl Derive {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Clone => "Clone",
            Self::Eq => "Eq",
            Self::Debug => "Debug",
        }
    }

    pub(super) const fn method(self) -> &'static str {
        match self {
            Self::Clone => "clone",
            Self::Eq => "eq",
            Self::Debug => "debug",
        }
    }

    pub(super) const fn helper_word(self) -> &'static str {
        match self {
            Self::Clone => "clone",
            Self::Eq => "eq",
            Self::Debug => "debug",
        }
    }
}

#[derive(Clone)]
pub(super) struct Field {
    pub(super) name: String,
    pub(super) ty: TypeExpr,
}

#[derive(Clone)]
pub(super) struct Variant {
    pub(super) name: String,
    pub(super) fields: Vec<TypeExpr>,
}

#[derive(Clone)]
pub(super) enum TypeBody {
    Struct(Vec<Field>),
    Enum(Vec<Variant>),
}

#[derive(Clone)]
pub(super) struct TypeDef {
    pub(super) name: String,
    pub(super) span: ByteSpan,
    pub(super) body: TypeBody,
    pub(super) derives: BTreeSet<Derive>,
}

pub(super) enum Leaf<'a> {
    Int,
    Bool,
    Float,
    String,
    Array { length: u64, element: &'a TypeExpr },
    Named(&'a str),
}

pub(super) fn classify(ty: &TypeExpr) -> Option<Leaf<'_>> {
    match ty {
        TypeExpr::Named(name) => Some(match name.as_str() {
            "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "be_u16" | "be_u32"
            | "be_u64" => Leaf::Int,
            "bool" => Leaf::Bool,
            "f32" | "f64" => Leaf::Float,
            "string" => Leaf::String,
            _ => Leaf::Named(name.as_str()),
        }),
        TypeExpr::Range { .. } => Some(Leaf::Int),
        TypeExpr::Array {
            length: Some(text),
            element,
        } => text
            .parse::<u64>()
            .ok()
            .map(|length| Leaf::Array { length, element }),
        _ => None,
    }
}

pub(super) fn collect(
    items: &[Item],
    errors: &mut Vec<Diagnostic>,
    file: &str,
) -> BTreeMap<String, TypeDef> {
    let mut types = BTreeMap::new();
    for item in items {
        match &item.kind {
            ItemKind::Struct(item_struct) => {
                let derives =
                    parse_derives(&item_struct.attributes, errors, file).unwrap_or_default();
                let fields = item_struct
                    .fields
                    .iter()
                    .map(field_info)
                    .collect::<Vec<_>>();
                types.insert(
                    item_struct.name.clone(),
                    TypeDef {
                        name: item_struct.name.clone(),
                        span: item.span,
                        body: TypeBody::Struct(fields),
                        derives,
                    },
                );
            }
            ItemKind::Enum(item_enum) => {
                let derives =
                    parse_derives(&item_enum.attributes, errors, file).unwrap_or_default();
                let variants = item_enum
                    .variants
                    .iter()
                    .map(|variant| Variant {
                        name: variant.name.clone(),
                        fields: variant.fields.clone(),
                    })
                    .collect::<Vec<_>>();
                types.insert(
                    item_enum.name.clone(),
                    TypeDef {
                        name: item_enum.name.clone(),
                        span: item.span,
                        body: TypeBody::Enum(variants),
                        derives,
                    },
                );
            }
            ItemKind::Function(function) => {
                reject_derive(&function.attributes, errors, file);
            }
            ItemKind::Trait(item_trait) => {
                reject_derive(&item_trait.constraints, errors, file);
            }
            _ => {}
        }
    }
    types
}

fn field_info(field: &FieldDef) -> Field {
    Field {
        name: field.name.clone(),
        ty: field.ty.clone(),
    }
}

fn reject_derive(attributes: &[Attribute], errors: &mut Vec<Diagnostic>, file: &str) {
    for attribute in attributes {
        if attribute.name == "derive" {
            push_error(
                errors,
                file,
                attribute.span,
                "`#[derive]` is only supported on structs and enums".to_owned(),
                "move the derive attribute to a struct or enum declaration",
            );
        }
    }
}

fn parse_derives(
    attributes: &[Attribute],
    errors: &mut Vec<Diagnostic>,
    file: &str,
) -> Option<BTreeSet<Derive>> {
    let mut derives = BTreeSet::new();
    let mut present = false;
    for attribute in attributes {
        if attribute.name != "derive" {
            continue;
        }
        present = true;
        let Some(arg) = attribute.arg.as_deref() else {
            push_error(
                errors,
                file,
                attribute.span,
                "`#[derive]` needs a trait list".to_owned(),
                "write `#[derive(Clone, Eq, Debug)]`",
            );
            continue;
        };
        for raw in arg.split(',') {
            let name = raw.trim();
            let Some(derive) = parse_derive_name(name) else {
                push_error(
                    errors,
                    file,
                    attribute.span,
                    format!("unsupported derive `{name}`"),
                    "use `Clone`, `Eq` or `Debug`",
                );
                continue;
            };
            derives.insert(derive);
        }
    }
    if present { Some(derives) } else { None }
}

fn parse_derive_name(name: &str) -> Option<Derive> {
    match name {
        "Clone" => Some(Derive::Clone),
        "Eq" => Some(Derive::Eq),
        "Debug" => Some(Derive::Debug),
        _ => None,
    }
}

pub(super) fn push_error(
    errors: &mut Vec<Diagnostic>,
    file: &str,
    span: ByteSpan,
    message: String,
    help: &str,
) {
    if let Ok(diagnostic) = Diagnostic::try_new("E0001", Severity::Error, Stage::Parser, message) {
        errors.push(
            diagnostic
                .with_file(file.to_owned())
                .with_span(span)
                .with_help(help),
        );
    }
}
