use super::vector_names::is_builtin_type_name;
use super::{BUILTIN_TYPES, Resolver};
use crate::def::DefKind;
use crate::ids::DefId;
use crate::scope::ScopeKind;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, ExprKind, FieldInit, Pattern, SizeofOperand, TypeExpr};
use std::collections::BTreeSet;
mod expr_ext1;
