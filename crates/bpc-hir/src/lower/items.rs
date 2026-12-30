use super::{Binding, Lowerer};
use crate::ids::{EnumId, FunctionId, GlobalId, StructId};
use crate::module::{
    AlgebraMode, BuiltinFunction, HirEnum, HirField, HirFunction, HirFunctionKind, HirGlobal,
    HirStruct, HirVariant,
};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{ItemKind, StmtKind};
use bpc_resolver::DefKind;
use bpc_typecheck::Ty;
use std::collections::HashMap;
mod items_ext1;
