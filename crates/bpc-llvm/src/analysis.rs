use crate::analysis_ptr::infer_pointer_flags;
use crate::support::{DOUBLE, PTR, scalar_type};
use bpc_hir::FunctionId;
use bpc_mir::{MirFunction, MirInstr, MirProgram, MirVReg, Range};
use bpc_typecheck::Ty;

pub struct FunctionAnalysis {
    pub vtypes: Vec<&'static str>,
    pub callee: Vec<Option<FunctionId>>,
    pub const_int: Vec<Option<u64>>,
    pub single_range: Vec<Option<Range>>,
    pub position_ranges: Vec<Vec<Vec<Range>>>,
    pub slot_origin: Vec<Option<usize>>,
}

pub fn dest_of(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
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
        | MirInstr::ScanEq { dest, .. }
        | MirInstr::Select { dest, .. } => Some(*dest),
        MirInstr::Call { dest, .. } => *dest,
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::VectorBinary { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. } => None,
    }
}

pub fn compute_callees(function: &MirFunction) -> Vec<Option<FunctionId>> {
    let count = function.vregs.len();
    let mut callee: Vec<Option<FunctionId>> = vec![None; count];
    let mut ambiguous = vec![false; count];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::FuncAddr { dest, function: id } = instr
                && !ambiguous[dest.index()]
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
                match (callee[d], callee[s]) {
                    (None, Some(value)) if !ambiguous[d] => {
                        callee[d] = Some(value);
                        changed = true;
                    }
                    (Some(value), None) if !ambiguous[s] => {
                        callee[s] = Some(value);
                        changed = true;
                    }
                    (Some(a), Some(b)) if a != b => {
                        if !ambiguous[d] {
                            ambiguous[d] = true;
                            callee[d] = None;
                            changed = true;
                        }
                        if !ambiguous[s] {
                            ambiguous[s] = true;
                            callee[s] = None;
                            changed = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        if !changed {
            break;
        }
    }
    callee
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

fn compute_slot_origin(function: &MirFunction, def_count: &[usize]) -> Vec<Option<usize>> {
    let mut origin: Vec<Option<usize>> = vec![None; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::SlotAddr { dest, slot } = instr
                && def_count.get(dest.index()).copied().unwrap_or(0) == 1
            {
                origin[dest.index()] = Some(slot.index());
            }
        }
    }
    for _ in 0..64 {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                let (dest, source) = match instr {
                    MirInstr::Copy { dest, source }
                    | MirInstr::Offset {
                        dest, base: source, ..
                    }
                    | MirInstr::Index {
                        dest, base: source, ..
                    } => (*dest, *source),
                    _ => continue,
                };
                if def_count.get(dest.index()).copied().unwrap_or(0) != 1 {
                    continue;
                }
                if origin[dest.index()].is_none() && origin[source.index()].is_some() {
                    origin[dest.index()] = origin[source.index()];
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    origin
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
        let mut const_int = vec![None; count];
        for block in &function.blocks {
            for instr in &block.instrs {
                if let Some(dest) = dest_of(instr)
                    && let Some(slot) = def_count.get_mut(dest.index())
                {
                    *slot = slot.saturating_add(1);
                }
            }
        }
        for block in &function.blocks {
            for instr in &block.instrs {
                if let MirInstr::Const {
                    dest,
                    value: bpc_mir::MirConst::Int(bits),
                } = instr
                    && def_count.get(dest.index()).copied().unwrap_or(0) == 1
                {
                    const_int[dest.index()] = Some(*bits);
                }
            }
        }
        let facts = bpc_mir::range_facts(function);
        let single_range = compute_ranges(function, &def_count, &facts);
        let position_ranges = bpc_mir::position_ranges(function);
        let callee = compute_callees(function);
        let slot_origin = compute_slot_origin(function, &def_count);
        Self {
            vtypes,
            callee,
            const_int,
            single_range,
            position_ranges,
            slot_origin,
        }
    }
}
