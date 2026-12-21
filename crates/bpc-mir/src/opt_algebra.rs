use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirVRegInfo};
use crate::opt_const::{const_u64, is_float};
use crate::opt_range::{Range, get, transfer_instr};
use crate::opt_range_ops::checked_multiply_range;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

#[derive(Clone, Copy)]
enum Expr {
    Xor(MirVReg, MirVReg),
    ShiftLeft(MirVReg, MirVReg),
    Multiply(MirVReg, MirVReg),
}

#[derive(Default)]
struct Facts {
    consts: HashMap<MirVReg, u64>,
    exprs: HashMap<MirVReg, Expr>,
}

struct RewriteContext {
    base: usize,
    extra: Vec<MirVRegInfo>,
}

pub fn simplify_algebra(function: &mut MirFunction) {
    let states = crate::opt_bce::range_states(function);
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let mut context = RewriteContext {
        base: function.vregs.len(),
        extra: Vec::new(),
    };
    for (index, block) in function.blocks.iter_mut().enumerate() {
        let mut state = states.get(index).cloned().flatten();
        let mut facts = Facts::default();
        let mut kept = Vec::with_capacity(block.instrs.len());
        for instr in block.instrs.drain(..) {
            let Some(replacements) =
                simplify_instr(&instr, &facts, state.as_deref(), &types, &mut context)
            else {
                facts.record(&instr, &mut state);
                kept.push(instr);
                continue;
            };
            for replacement in replacements {
                let total = context.base.saturating_add(context.extra.len());
                if let Some(values) = state.as_mut()
                    && values.len() < total
                {
                    values.resize(total, Range::top());
                }
                facts.record(&replacement, &mut state);
                kept.push(replacement);
            }
        }
        block.instrs = kept;
    }
    function.vregs.extend(context.extra);
}

impl Facts {
    fn record(&mut self, instr: &MirInstr, state: &mut Option<Vec<Range>>) {
        match instr {
            MirInstr::Const { dest, value } => {
                self.set_const(*dest, const_u64(value));
                self.exprs.remove(dest);
            }
            MirInstr::Copy { dest, source } => {
                self.set_const(*dest, self.constant(*source));
                self.exprs.remove(dest);
            }
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => {
                self.set_const(*dest, None);
                self.exprs.remove(dest);
                match op {
                    BinaryOp::BitXor => self.exprs.insert(*dest, Expr::Xor(*left, *right)),
                    BinaryOp::ShiftLeft => self.exprs.insert(*dest, Expr::ShiftLeft(*left, *right)),
                    BinaryOp::Multiply => self.exprs.insert(*dest, Expr::Multiply(*left, *right)),
                    _ => None,
                };
            }
            _ => {
                if let Some(dest) = crate::opt::defined_vreg(instr) {
                    self.set_const(dest, None);
                    self.exprs.remove(&dest);
                }
            }
        }
        if let Some(values) = state.as_mut() {
            transfer_instr(instr, values);
        }
    }

    fn set_const(&mut self, dest: MirVReg, value: Option<u64>) {
        match value {
            Some(bits) => self.consts.insert(dest, bits),
            None => self.consts.remove(&dest),
        };
    }

    fn constant(&self, reg: MirVReg) -> Option<u64> {
        self.consts.get(&reg).copied()
    }
}

fn simplify_instr(
    instr: &MirInstr,
    facts: &Facts,
    state: Option<&[Range]>,
    types: &[Ty],
    context: &mut RewriteContext,
) -> Option<Vec<MirInstr>> {
    let MirInstr::Binary {
        dest,
        op,
        left,
        right,
    } = instr
    else {
        return None;
    };
    let ty = types.get(left.index())?;
    if is_float(ty) || !matches!(ty, Ty::Int(_)) {
        return None;
    }
    if *op == BinaryOp::Remainder {
        return reduce_product_remainder(*dest, *left, *right, facts, state, ty, context);
    }
    if left == right {
        return same_operand(*dest, *op, *left).map(|next| vec![next]);
    }
    let next = match op {
        BinaryOp::BitAnd => {
            let zero = facts.constant(*left) == Some(0) || facts.constant(*right) == Some(0);
            zero.then(|| crate::opt::const_instr(*dest, 0))
        }
        BinaryOp::BitOr => neutral(*dest, *left, *right, facts),
        BinaryOp::BitXor => {
            neutral(*dest, *left, *right, facts).or_else(|| cancel_xor(*dest, *left, *right, facts))
        }
        BinaryOp::ShiftRight => cancel_shift(*dest, *left, *right, facts, state),
        _ => None,
    };
    next.map(|item| vec![item])
}

fn reduce_product_remainder(
    dest: MirVReg,
    left: MirVReg,
    right: MirVReg,
    facts: &Facts,
    state: Option<&[Range]>,
    ty: &Ty,
    context: &mut RewriteContext,
) -> Option<Vec<MirInstr>> {
    if !matches!(ty, Ty::Int(IntKind::I64)) {
        return None;
    }
    let modulus = facts.constant(right)?;
    if !(2..=3_037_000_500).contains(&modulus) {
        return None;
    }
    let Expr::Multiply(first, second) = *facts.exprs.get(&left)? else {
        return None;
    };
    let first_range = get(state?, first);
    let second_range = get(state?, second);
    checked_multiply_range(first_range, second_range)?;
    let bound = i64::try_from(modulus - 1).ok()?;
    if within_residue(first_range, bound) && within_residue(second_range, bound) {
        return None;
    }
    let left_rem = alloc_reg(context, ty);
    let mut sequence = vec![binary(left_rem, BinaryOp::Remainder, first, right)];
    let right_rem = if second == first {
        left_rem
    } else {
        let reg = alloc_reg(context, ty);
        sequence.push(binary(reg, BinaryOp::Remainder, second, right));
        reg
    };
    let product = alloc_reg(context, ty);
    sequence.push(binary(product, BinaryOp::Multiply, left_rem, right_rem));
    sequence.push(binary(dest, BinaryOp::Remainder, product, right));
    Some(sequence)
}

fn alloc_reg(context: &mut RewriteContext, ty: &Ty) -> MirVReg {
    let reg = MirVReg::new(context.base.saturating_add(context.extra.len()));
    context.extra.push(MirVRegInfo { ty: ty.clone() });
    reg
}

fn binary(dest: MirVReg, op: BinaryOp, left: MirVReg, right: MirVReg) -> MirInstr {
    MirInstr::Binary {
        dest,
        op,
        left,
        right,
    }
}

fn within_residue(range: Range, bound: i64) -> bool {
    range.lo >= -bound && range.hi <= bound
}

fn copy_reg(dest: MirVReg, source: MirVReg) -> MirInstr {
    MirInstr::Copy { dest, source }
}

fn same_operand(dest: MirVReg, op: BinaryOp, operand: MirVReg) -> Option<MirInstr> {
    match op {
        BinaryOp::BitAnd | BinaryOp::BitOr => Some(copy_reg(dest, operand)),
        BinaryOp::BitXor
        | BinaryOp::Subtract
        | BinaryOp::NotEqual
        | BinaryOp::Less
        | BinaryOp::Greater => Some(crate::opt::const_instr(dest, 0)),
        BinaryOp::Equal | BinaryOp::LessEqual | BinaryOp::GreaterEqual => {
            Some(crate::opt::const_instr(dest, 1))
        }
        _ => None,
    }
}

fn neutral(dest: MirVReg, left: MirVReg, right: MirVReg, facts: &Facts) -> Option<MirInstr> {
    if facts.constant(right) == Some(0) {
        return Some(copy_reg(dest, left));
    }
    if facts.constant(left) == Some(0) {
        return Some(copy_reg(dest, right));
    }
    None
}

fn cancel_xor(dest: MirVReg, left: MirVReg, right: MirVReg, facts: &Facts) -> Option<MirInstr> {
    let from_right = facts
        .constant(right)
        .and_then(|mask| xor_other(facts, left, mask));
    if let Some(source) = from_right {
        return Some(copy_reg(dest, source));
    }
    let from_left = facts
        .constant(left)
        .and_then(|mask| xor_other(facts, right, mask));
    from_left.map(|source| copy_reg(dest, source))
}

fn xor_other(facts: &Facts, reg: MirVReg, mask: u64) -> Option<MirVReg> {
    let Expr::Xor(first, second) = *facts.exprs.get(&reg)? else {
        return None;
    };
    if facts.constant(second) == Some(mask) {
        Some(first)
    } else if facts.constant(first) == Some(mask) {
        Some(second)
    } else {
        None
    }
}

fn cancel_shift(
    dest: MirVReg,
    left: MirVReg,
    right: MirVReg,
    facts: &Facts,
    state: Option<&[Range]>,
) -> Option<MirInstr> {
    let amount = shift_amount(facts.constant(right)?);
    let Expr::ShiftLeft(inner, amount_reg) = *facts.exprs.get(&left)? else {
        return None;
    };
    let inner_amount = shift_amount(facts.constant(amount_reg)?);
    if amount != inner_amount {
        return None;
    }
    if amount == 0 {
        return Some(copy_reg(dest, inner));
    }
    let range = get(state?, inner);
    fits_roundtrip(range, amount).then_some(copy_reg(dest, inner))
}

fn shift_amount(value: u64) -> u32 {
    u32::try_from(value & 63).unwrap_or(0)
}

fn fits_roundtrip(range: Range, amount: u32) -> bool {
    if amount == 0 {
        return true;
    }
    let Some(limit) = 1_i64.checked_shl(63 - amount) else {
        return false;
    };
    let low = limit.wrapping_neg();
    let high = limit.wrapping_sub(1);
    range.lo >= low && range.hi <= high
}
