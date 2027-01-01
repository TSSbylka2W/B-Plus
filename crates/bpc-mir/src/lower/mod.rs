mod instr;
mod memory;
mod place;
mod scan;
mod simd;
mod slice;
use crate::debug_info::{MirDebugFunction, MirDebugMap};
use crate::error::MirError;
use crate::ids::{MirBlockId, MirSlotId, MirVReg};
use crate::ir::{
    MirBlock, MirFunction, MirGlobal, MirInstr, MirProgram, MirSlot, MirTerminator, MirVRegInfo,
};
use bpc_bir::{BirFunction, BirProgram, BirTerminator};
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use bpc_hir::{BuiltinFunction, FunctionId, GlobalId, HirFunctionKind, HirProgram};
use bpc_typecheck::{LayoutEngine, Ty};
use std::collections::HashMap;
#[derive(Clone, Copy, Debug)]
pub enum Storage {
    Reg(MirVReg),
    Slot(MirSlotId),
}
pub fn lower_program(
    hir: &HirProgram,
    bir: &BirProgram,
    file: &str,
) -> Result<MirProgram, MirError> {
    lower_program_impl(hir, bir, file, false).map(|(program, _)| program)
}

pub fn lower_program_with_debug(
    hir: &HirProgram,
    bir: &BirProgram,
    file: &str,
) -> Result<(MirProgram, MirDebugMap), MirError> {
    lower_program_impl(hir, bir, file, true)
}

fn lower_program_impl(
    hir: &HirProgram,
    bir: &BirProgram,
    file: &str,
    collect_debug: bool,
) -> Result<(MirProgram, MirDebugMap), MirError> {
    let mut lowerer = Lowerer::new(hir, file);
    lowerer.collect_debug = collect_debug;
    lowerer.global_types = bir
        .globals
        .iter()
        .map(|global| (global.id, global.ty.clone()))
        .collect();
    let globals = bir
        .globals
        .iter()
        .map(|global| {
            let bytes = u32::try_from(lowerer.layouts.size_of(&global.ty)).unwrap_or(u32::MAX);
            let align = u32::try_from(lowerer.layouts.align_of(&global.ty).max(1)).unwrap_or(1);
            let align = if bytes >= 32 { align.max(64) } else { align };
            MirGlobal {
                id: global.id,
                def: global.def,
                name: global.name.clone(),
                ty: global.ty.clone(),
                mutable: global.mutable,
                bytes,
                align,
            }
        })
        .collect();
    let builtins = hir
        .functions
        .iter()
        .filter_map(|function| match function.kind {
            HirFunctionKind::Builtin(kind) => Some((function.id, kind)),
            HirFunctionKind::User => None,
        })
        .collect::<Vec<(FunctionId, BuiltinFunction)>>();
    let mut functions = Vec::with_capacity(bir.functions.len());
    for function in &bir.functions {
        functions.push(lowerer.lower_function(function));
    }
    if lowerer.errors.is_empty() {
        Ok((
            MirProgram {
                globals,
                functions,
                builtins,
            },
            MirDebugMap {
                functions: lowerer.debug_functions,
            },
        ))
    } else {
        Err(MirError::new(lowerer.errors))
    }
}
pub struct Lowerer<'a> {
    pub hir: &'a HirProgram,
    pub file: &'a str,
    pub layouts: &'a LayoutEngine,
    pub errors: Vec<Diagnostic>,
    pub global_types: HashMap<GlobalId, Ty>,
    pub reg_types: Vec<Ty>,
    pub storages: Vec<Storage>,
    pub vregs: Vec<MirVRegInfo>,
    pub slots: Vec<MirSlot>,
    pub blocks: Vec<MirBlock>,
    pub current: Option<MirBlockId>,
    pub return_type: Ty,
    pub sret: Option<MirVReg>,
    pub addressed: Vec<bool>,
    pub function_refs: HashMap<bpc_bir::RegId, FunctionId>,
    pub bounded_slots: HashMap<MirSlotId, u64>,
    pub bounded_addr: HashMap<MirVReg, u64>,
    pub const_vregs: HashMap<MirVReg, u64>,
    pub collect_debug: bool,
    pub debug_current: ByteSpan,
    pub debug_blocks: Vec<Vec<ByteSpan>>,
    pub debug_functions: Vec<MirDebugFunction>,
}
mod mod_ext1;
