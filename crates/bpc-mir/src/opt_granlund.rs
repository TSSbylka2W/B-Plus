use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_granlund_emit::{Builder, build_plan};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

const MAX_INSTRS: usize = 40_000;
const MAX_VREGS: usize = 8_000;
const MAX_REWRITES: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DivisionPlan {
    Power { shift: u32 },
    Magic { magic: u64, shift: u32 },
    High { divisor: u64 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OperandKind {
    Signed,
    Unsigned,
}

pub fn plan_division(divisor: u64) -> Option<DivisionPlan> {
    if divisor < 2 {
        return None;
    }
    if divisor.is_power_of_two() {
        return Some(DivisionPlan::Power {
            shift: divisor.trailing_zeros(),
        });
    }
    if divisor > (1_u64 << 63) {
        return Some(DivisionPlan::High { divisor });
    }
    let log = 64 - (divisor - 1).leading_zeros();
    let numerator = 1_u128 << (64 + log);
    let full = (numerator / u128::from(divisor)) + 1;
    let magic = full.checked_sub(1_u128 << 64)?;
    Some(DivisionPlan::Magic {
        magic: u64::try_from(magic).ok()?,
        shift: log - 1,
    })
}

fn int_kind(types: &[Ty], reg: MirVReg) -> Option<IntKind> {
    match types.get(reg.index()) {
        Some(Ty::Int(kind)) => Some(*kind),
        _ => None,
    }
}

fn operand_kind(types: &[Ty], dest: MirVReg, left: MirVReg, right: MirVReg) -> Option<OperandKind> {
    let kind = int_kind(types, dest)?;
    if int_kind(types, left) != Some(kind) || int_kind(types, right) != Some(kind) {
        return None;
    }
    match kind {
        IntKind::I64 => Some(OperandKind::Signed),
        IntKind::U64 => Some(OperandKind::Unsigned),
        _ => None,
    }
}

fn constant_divisor(
    kind: OperandKind,
    constants: &HashMap<MirVReg, u64>,
    right: MirVReg,
) -> Option<u64> {
    let bits = *constants.get(&right)?;
    match kind {
        OperandKind::Signed => {
            let divisor = bits.cast_signed();
            (divisor >= 2).then_some(bits)
        }
        OperandKind::Unsigned => (bits >= 2).then_some(bits),
    }
}

fn resolve_const(
    reg: MirVReg,
    defs: &HashMap<MirVReg, &MirInstr>,
    memo: &mut HashMap<MirVReg, u64>,
    depth: usize,
) -> Option<u64> {
    if let Some(value) = memo.get(&reg).copied() {
        return Some(value);
    }
    if depth > 64 {
        return None;
    }
    let value = match defs.get(&reg)? {
        MirInstr::Const {
            value: MirConst::Int(bits),
            ..
        } => *bits,
        MirInstr::Copy { source, .. } => resolve_const(*source, defs, memo, depth + 1)?,
        _ => return None,
    };
    memo.insert(reg, value);
    Some(value)
}

fn constant_bits(function: &MirFunction) -> HashMap<MirVReg, u64> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for param in &function.params {
        if let Some(slot) = counts.get_mut(param.index()) {
            *slot = slot.saturating_add(1);
        }
    }
    for instr in function.blocks.iter().flat_map(|block| &block.instrs) {
        if let Some(dest) = crate::opt::defined_vreg(instr)
            && let Some(slot) = counts.get_mut(dest.index())
        {
            *slot = slot.saturating_add(1);
        }
    }
    let mut defs = HashMap::new();
    for instr in function.blocks.iter().flat_map(|block| &block.instrs) {
        if let Some(dest) = crate::opt::defined_vreg(instr)
            && counts.get(dest.index()).copied() == Some(1)
        {
            defs.insert(dest, instr);
        }
    }
    let mut memo = HashMap::new();
    for &reg in defs.keys() {
        resolve_const(reg, &defs, &mut memo, 0);
    }
    memo
}

fn eligible(
    instr: &MirInstr,
    types: &[Ty],
    constants: &HashMap<MirVReg, u64>,
) -> Option<(MirVReg, MirVReg, OperandKind, u64, DivisionPlan, bool)> {
    let MirInstr::Binary {
        dest,
        op,
        left,
        right,
    } = instr
    else {
        return None;
    };
    if !matches!(op, BinaryOp::Divide | BinaryOp::Remainder) {
        return None;
    }
    let kind = operand_kind(types, *dest, *left, *right)?;
    let divisor = constant_divisor(kind, constants, *right)?;
    let plan = plan_division(divisor)?;
    Some((
        *dest,
        *left,
        kind,
        divisor,
        plan,
        *op == BinaryOp::Remainder,
    ))
}

fn proven_nonnegative(
    ranges: &[Vec<Vec<crate::opt_range::Range>>],
    block: usize,
    position: usize,
    left: MirVReg,
) -> bool {
    ranges
        .get(block)
        .and_then(|rows| rows.get(position))
        .is_some_and(|state| crate::opt_range::get(state, left).lo >= 0)
}

fn reduce_scoped(function: &mut MirFunction, include_signed: bool) -> bool {
    let instr_count: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if instr_count > MAX_INSTRS || function.vregs.len() > MAX_VREGS {
        return false;
    }
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let constants = constant_bits(function);
    let ranges = if include_signed {
        crate::opt_range::position_ranges(function)
    } else {
        Vec::new()
    };
    let base = function.vregs.len();
    let mut extra = Vec::new();
    let mut rewrites = 0_usize;
    for (block_index, block) in function.blocks.iter_mut().enumerate() {
        if rewrites >= MAX_REWRITES {
            break;
        }
        let old = std::mem::take(&mut block.instrs);
        let mut kept = Vec::with_capacity(old.len());
        for (position, instr) in old.into_iter().enumerate() {
            if rewrites < MAX_REWRITES
                && let Some((dest, left, raw_kind, divisor, plan, remainder)) =
                    eligible(&instr, &types, &constants)
            {
                let kind = if raw_kind == OperandKind::Signed
                    && proven_nonnegative(&ranges, block_index, position, left)
                {
                    OperandKind::Unsigned
                } else {
                    raw_kind
                };
                if include_signed || kind == OperandKind::Unsigned {
                    let mut replacement = Vec::new();
                    let mut builder = Builder {
                        out: &mut replacement,
                        extra: &mut extra,
                        base,
                    };
                    build_plan(&mut builder, dest, left, kind, divisor, plan, remainder);
                    kept.extend(replacement);
                    rewrites = rewrites.saturating_add(1);
                    continue;
                }
            }
            kept.push(instr);
        }
        block.instrs = kept;
    }
    function.vregs.extend(extra);
    rewrites > 0
}

pub fn reduce_granlund(function: &mut MirFunction) -> bool {
    reduce_scoped(function, true)
}

pub fn reduce_granlund_unsigned(function: &mut MirFunction) -> bool {
    reduce_scoped(function, false)
}
