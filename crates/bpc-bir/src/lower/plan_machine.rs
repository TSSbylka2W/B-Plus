use crate::ids::{BlockId, RegId};
use crate::ir::{BirConst, BirInstr, BirTerminator};
use crate::lower::Lowerer;
use bpc_hir::{FunctionId, HirProgram, HirStateTarget, HirTransition};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

pub struct PlanIndex<'a> {
    pub hir: &'a HirProgram,
    pub state_maps: Vec<Vec<RegId>>,
    pub fire_maps: Vec<Vec<RegId>>,
    pub stdin_events: Vec<String>,
    pub state_reg: RegId,
    pub entered_reg: RegId,
    pub monotonic: Option<FunctionId>,
}
mod plan_machine_ext1;
