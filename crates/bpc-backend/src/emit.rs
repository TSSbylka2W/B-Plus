use crate::abi::Abi;
use crate::error::BackendError;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Reg};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirConst, MirFunction, MirInstr, MirVReg};
use bpc_typecheck::Ty;

pub struct Emitter<'a> {
    pub(super) asm: &'a mut Assembler,
    pub(super) layout: &'a mut Layout,
    pub(super) function: &'a MirFunction,
    pub(super) slots: Vec<i32>,
    pub(super) abi: Abi,
    pub(super) consts: Vec<Option<i64>>,
    pub(super) static_consts: Vec<Option<i64>>,
    pub(super) func_targets: Vec<Option<FunctionId>>,
    pub(super) builtins: &'a [(FunctionId, BuiltinFunction)],
    pub(super) alloc_regs: Vec<Option<Reg>>,
    pub(super) addr_ok: Vec<bool>,
    pub(super) addr_desc: Vec<Option<crate::emit_addr::AddrDesc>>,
    pub(super) addr_deps: Vec<Vec<usize>>,
    pub(super) nonneg: Vec<bool>,
    pub(super) range_rows: Vec<Vec<Vec<bpc_mir::Range>>>,
    pub(super) ranges: Vec<bpc_mir::Range>,
    pub(super) vec_avx: bool,
    pub(super) vec_cache: Vec<(i32, crate::x64::Xmm)>,
    saved_regs: Vec<Reg>,
    frame: i32,
    frame_base: i32,
}
mod emit_ext1;
