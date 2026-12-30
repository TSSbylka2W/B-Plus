use super::Checker;
use crate::ty::Ty;
use bpc_parser::ast::{
    AssignOp, Block, EntryItem, Expr, ExprKind, FireItem, FunctionItem, ItemKind, PipelineItem,
    StateItem, StateMember, Stmt, StmtKind, StructItem, Transition,
};

const PIPELINE_SYMBOLS: &[&str] = &["dispatch", "input", "transient", "output"];
const TIMEOUT_MSG: &str = "state timeout must be an integer number of milliseconds";
const GUARD_MSG: &str = "use a boolean expression for the guard";
mod items_part1;
mod items_part2;
pub use self::items_part2::*;
