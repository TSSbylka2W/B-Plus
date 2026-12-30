use super::{Binding, Lowerer};
use crate::expr::{HirExpr, HirExprKind, HirLiteral};
use crate::module::{BuiltinFunction, HirFunctionKind};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, SizeofOperand, UnaryOp};
use bpc_typecheck::Ty;
mod expr_part1;
