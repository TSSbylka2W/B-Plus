use crate::analysis_origin::{OriginInfo, compute_origins};
use crate::analysis_ptr::infer_pointer_flags;
use crate::support::{DOUBLE, PTR, scalar_type};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirFunction, MirInstr, MirProgram, MirVReg, Range};
use bpc_typecheck::Ty;
use std::collections::HashMap;

pub struct FunctionAnalysis {
    pub vtypes: Vec<&'static str>,
    pub callee: Vec<Option<FunctionId>>,
    pub const_int: Vec<Option<u64>>,
    pub single_range: Vec<Option<Range>>,
    pub position_ranges: Vec<Vec<Vec<Range>>>,
    pub facts: Vec<Vec<bpc_mir::InstrFacts>>,
    pub origins: Vec<OriginInfo>,
    pub origin_of: Vec<Option<usize>>,
}

pub fn dest_of(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::MulHigh { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::VectorBinary { dest, .. }
        | MirInstr::VectorSimd { dest, .. }
        | MirInstr::VectorUnary { dest, .. }
        | MirInstr::ShuffleLut { dest, .. }
        | MirInstr::ScanEq { dest, .. }
        | MirInstr::Select { dest, .. } => Some(*dest),
        MirInstr::Call { dest, .. } => *dest,
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => None,
    }
}

pub fn compute_callees(function: &MirFunction) -> Vec<Option<FunctionId>> {
    let count = function.vregs.len();
    let mut def_count = vec![0_usize; count];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = dest_of(instr)
                && let Some(slot) = def_count.get_mut(dest.index())
            {
                *slot = slot.saturating_add(1);
            }
        }
    }
    let mut callee: Vec<Option<FunctionId>> = vec![None; count];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::FuncAddr { dest, function: id } = instr
                && def_count[dest.index()] == 1
            {
                callee[dest.index()] = Some(*id);
            }
        }
    }
    for _ in 0..64 {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                let MirInstr::Copy { dest, source } = instr else {
                    continue;
                };
                let d = dest.index();
                let s = source.index();
                if def_count[d] != 1 || def_count[s] != 1 {
                    continue;
                }
                if callee[d].is_none()
                    && let Some(value) = callee[s]
                {
                    callee[d] = Some(value);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    callee
}

fn compute_const_int(function: &MirFunction, def_count: &[usize]) -> Vec<Option<u64>> {
    let mut const_int = vec![None; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::Const {
                dest,
                value: bpc_mir::MirConst::Int(bits),
            } = instr
                && def_count.get(dest.index()).copied().unwrap_or(0) == 1
                && let Some(slot) = const_int.get_mut(dest.index())
            {
                *slot = Some(*bits);
            }
        }
    }
    for _ in 0..64 {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                let MirInstr::Copy { dest, source } = instr else {
                    continue;
                };
                let Some(value) = const_int.get(source.index()).copied().flatten() else {
                    continue;
                };
                if def_count.get(dest.index()).copied().unwrap_or(0) == 1
                    && let Some(slot) = const_int.get_mut(dest.index())
                    && slot.is_none()
                {
                    *slot = Some(value);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    const_int
}

fn compute_ranges(
    function: &MirFunction,
    def_count: &[usize],
    facts: &[Vec<bpc_mir::InstrFacts>],
) -> Vec<Option<Range>> {
    let mut ranges: Vec<Option<Range>> = vec![None; function.vregs.len()];
    for (index, block) in function.blocks.iter().enumerate() {
        for (position, instr) in block.instrs.iter().enumerate() {
            let Some(dest) = dest_of(instr) else {
                continue;
            };
            if def_count.get(dest.index()).copied().unwrap_or(0) == 1 {
                ranges[dest.index()] = facts
                    .get(index)
                    .and_then(|row| row.get(position))
                    .and_then(|item| item.range);
            }
        }
    }
    for (index, param) in function.params.iter().enumerate() {
        if def_count.get(param.index()).copied().unwrap_or(0) == 0
            && let Some((lo, hi)) = function.param_ranges.get(index).copied().flatten()
            && lo <= hi
        {
            ranges[param.index()] = Some(Range { lo, hi });
        }
    }
    ranges
}

impl FunctionAnalysis {
    pub fn new(program: &MirProgram, function: &MirFunction) -> Self {
        let ptr = infer_pointer_flags(program, function);
        let vtypes = function
            .vregs
            .iter()
            .enumerate()
            .map(|(index, info)| {
                if ptr.get(index).copied().unwrap_or(false) {
                    PTR
                } else if matches!(info.ty, Ty::F32 | Ty::F64) {
                    DOUBLE
                } else {
                    scalar_type(&info.ty)
                }
            })
            .collect();
        let count = function.vregs.len();
        let mut def_count = vec![0_usize; count];
        for block in &function.blocks {
            for instr in &block.instrs {
                if let Some(dest) = dest_of(instr)
                    && let Some(slot) = def_count.get_mut(dest.index())
                {
                    *slot = slot.saturating_add(1);
                }
            }
        }
        let const_int = compute_const_int(function, &def_count);
        let callee = compute_callees(function);
        let callees: HashMap<MirVReg, FunctionId> = callee
            .iter()
            .enumerate()
            .filter_map(|(index, id)| id.map(|id| (MirVReg::new(index), id)))
            .collect();
        let returns: HashMap<FunctionId, (i64, i64)> = program
            .functions
            .iter()
            .filter_map(|item| item.return_range.map(|range| (item.id, range)))
            .collect();
        let builtins: HashMap<FunctionId, BuiltinFunction> =
            program.builtins.iter().copied().collect();
        let context = bpc_mir::CallContext {
            callees: &callees,
            returns: &returns,
            builtins: &builtins,
        };
        let facts = bpc_mir::range_facts_with(function, Some(&context));
        let single_range = compute_ranges(function, &def_count, &facts);
        let position_ranges = bpc_mir::position_ranges_with(function, Some(&context));
        let (origins, origin_of) = compute_origins(program, function, &def_count);
        Self {
            vtypes,
            callee,
            const_int,
            single_range,
            position_ranges,
            facts,
            origins,
            origin_of,
        }
    }
}
