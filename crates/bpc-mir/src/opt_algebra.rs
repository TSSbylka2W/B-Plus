use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_const::{const_u64, is_float};
use crate::opt_range::{Range, get, transfer_instr};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;
use std::collections::HashMap;

#[derive(Clone, Copy)]
enum Expr {
    Xor(MirVReg, MirVReg),
    ShiftLeft(MirVReg, MirVReg),
}

#[derive(Default)]
struct Facts {
    consts: HashMap<MirVReg, u64>,
    exprs: HashMap<MirVReg, Expr>,
}

pub fn simplify_algebra(function: &mut MirFunction) {
    let states = crate::opt_bce::range_states(function);
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    for (index, block) in function.blocks.iter_mut().enumerate() {
        let mut state = states.get(index).cloned().flatten();
        let mut facts = Facts::default();
        for instr in &mut block.instrs {
            if let Some(next) = simplify_instr(instr, &facts, state.as_deref(), &types) {
                *instr = next;
            }
            facts.record(instr, &mut state);
        }
    }
}

impl Facts {
    fn record(&mut self, instr: &MirInstr, state: &mut Option<Vec<Range>>) {
        match instr {
            MirInstr::Const { dest, value } => {
                self.set_const(*dest, const_u64(value));
                self.exprs.remove(dest);
            }
            MirInstr::Copy { dest, source } => {
                let value = self.constant(*source);
                self.set_const(*dest, value);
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
                    BinaryOp::BitXor => {
                        self.exprs.insert(*dest, Expr::Xor(*left, *right));
                    }
                    BinaryOp::ShiftLeft => {
                        self.exprs.insert(*dest, Expr::ShiftLeft(*left, *right));
                    }
                    _ => {}
                }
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
        if let Some(bits) = value {
            self.consts.insert(dest, bits);
        } else {
            self.consts.remove(&dest);
        }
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
) -> Option<MirInstr> {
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
    if left == right {
        return same_operand(*dest, *op, *left);
    }
    match op {
        BinaryOp::BitAnd => {
            let zero = facts.constant(*left) == Some(0) || facts.constant(*right) == Some(0);
            zero.then(|| zero_const(*dest))
        }
        BinaryOp::BitOr => neutral(*dest, *left, *right, facts),
        BinaryOp::BitXor => {
            neutral(*dest, *left, *right, facts).or_else(|| cancel_xor(*dest, *left, *right, facts))
        }
        BinaryOp::ShiftRight => cancel_shift(*dest, *left, *right, facts, state),
        _ => None,
    }
}

fn same_operand(dest: MirVReg, op: BinaryOp, operand: MirVReg) -> Option<MirInstr> {
    match op {
        BinaryOp::BitAnd | BinaryOp::BitOr => Some(MirInstr::Copy {
            dest,
            source: operand,
        }),
        BinaryOp::BitXor => Some(zero_const(dest)),
        _ => None,
    }
}

fn neutral(dest: MirVReg, left: MirVReg, right: MirVReg, facts: &Facts) -> Option<MirInstr> {
    if facts.constant(right) == Some(0) {
        return Some(MirInstr::Copy { dest, source: left });
    }
    if facts.constant(left) == Some(0) {
        return Some(MirInstr::Copy {
            dest,
            source: right,
        });
    }
    None
}

fn cancel_xor(dest: MirVReg, left: MirVReg, right: MirVReg, facts: &Facts) -> Option<MirInstr> {
    let from_right = facts
        .constant(right)
        .and_then(|mask| xor_other(facts, left, mask));
    if let Some(source) = from_right {
        return Some(MirInstr::Copy { dest, source });
    }
    let from_left = facts
        .constant(left)
        .and_then(|mask| xor_other(facts, right, mask));
    from_left.map(|source| MirInstr::Copy { dest, source })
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
        return Some(MirInstr::Copy {
            dest,
            source: inner,
        });
    }
    let range = get(state?, inner);
    fits_roundtrip(range, amount).then_some(MirInstr::Copy {
        dest,
        source: inner,
    })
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

fn zero_const(dest: MirVReg) -> MirInstr {
    MirInstr::Const {
        dest,
        value: MirConst::Int(0),
    }
}
