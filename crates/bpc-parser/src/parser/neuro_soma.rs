use super::{ParseResult, Parser};
use crate::ast::{
    Attribute, BinaryOp, Block, Expr, ExprKind, FunctionItem, Item, ItemKind, LetKeyword, LetStmt,
    Literal, Param, Stmt, StmtKind, TypeExpr,
};
use bpc_lexer::TokenKind;
use std::collections::HashMap;
use std::fmt::Write;
mod neuro_soma_part1;
mod neuro_soma_part2;
pub use self::neuro_soma_part2::*;
