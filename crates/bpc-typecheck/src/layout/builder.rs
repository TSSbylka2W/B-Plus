use super::attrs::{
    StructAttrs, align_up, base_layout, parse_field_attrs, parse_struct_attrs, push_error,
};
use super::hot;
use super::reorder;
use super::{FieldLayout, StructLayout};
use crate::ty::{Ty, resolve_type};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{FieldDef, ItemKind, Program, StructItem};
use bpc_resolver::{DefId, DefKind, Resolution};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub struct Builder<'a> {
    resolution: &'a Resolution,
    file: &'a str,
    items: HashMap<DefId, (StructItem, ByteSpan)>,
    layouts: BTreeMap<DefId, StructLayout>,
    visiting: BTreeSet<DefId>,
    hot: HashMap<String, u64>,
    errors: Vec<Diagnostic>,
}
mod builder_ext1;
