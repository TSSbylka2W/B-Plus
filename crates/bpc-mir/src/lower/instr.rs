mod instr_aggregate;

use super::{Lowerer, Storage};
use crate::ir::{MirConst, MirInstr};
use bpc_bir::{BirConst, BirInstr, RegId};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;

fn reinterpret_bytes(source: &Ty, target: &Ty) -> Option<u64> {
    let pair = matches!(source, Ty::Vector { .. } | Ty::Array { .. })
        && matches!(target, Ty::Vector { .. } | Ty::Array { .. });
    let bytes = target.fixed_bytes()?;
    if pair && bytes > 0 && source.fixed_bytes() == Some(bytes) {
        Some(bytes)
    } else {
        None
    }
}
mod instr_part1;
