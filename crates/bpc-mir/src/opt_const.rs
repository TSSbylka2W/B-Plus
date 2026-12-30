use crate::ids::MirVReg;
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use crate::opt_select::fold_select;
use crate::opt_simplify::simplify_binary;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

pub fn const_u64(value: &MirConst) -> Option<u64> {
    match value {
        MirConst::Int(bits) => Some(*bits),
        _ => None,
    }
}

pub fn is_float(ty: &Ty) -> bool {
    matches!(ty, Ty::F32 | Ty::F64)
}

pub fn fold_binary(op: BinaryOp, left: u64, right: u64, ty: &Ty) -> Option<u64> {
    if is_float(ty) {
        return None;
    }
    let a = left.cast_signed();
    let b = right.cast_signed();
    let unsigned = matches!(ty, Ty::Int(kind) if !kind.is_signed());
    let shift = shift_amount(right);
    let value = match op {
        BinaryOp::Add => left.wrapping_add(right),
        BinaryOp::Subtract => left.wrapping_sub(right),
        BinaryOp::Multiply => left.wrapping_mul(right),
        BinaryOp::Divide if unsigned => left.checked_div(right)?,
        BinaryOp::Divide => a.checked_div(b)?.cast_unsigned(),
        BinaryOp::Remainder if unsigned => left.checked_rem(right)?,
        BinaryOp::Remainder => a.checked_rem(b)?.cast_unsigned(),
        BinaryOp::BitAnd => left & right,
        BinaryOp::BitOr => left | right,
        BinaryOp::BitXor => left ^ right,
        BinaryOp::ShiftLeft => left.wrapping_shl(shift),
        BinaryOp::ShiftRight if unsigned => left.wrapping_shr(shift),
        BinaryOp::ShiftRight => a.wrapping_shr(shift).cast_unsigned(),
        BinaryOp::Equal => u64::from(left == right),
        BinaryOp::NotEqual => u64::from(left != right),
        BinaryOp::Less if unsigned => u64::from(left < right),
        BinaryOp::Less => u64::from(a < b),
        BinaryOp::LessEqual if unsigned => u64::from(left <= right),
        BinaryOp::LessEqual => u64::from(a <= b),
        BinaryOp::Greater if unsigned => u64::from(left > right),
        BinaryOp::Greater => u64::from(a > b),
        BinaryOp::GreaterEqual if unsigned => u64::from(left >= right),
        BinaryOp::GreaterEqual => u64::from(a >= b),
        BinaryOp::LogicalAnd => u64::from(left != 0 && right != 0),
        BinaryOp::LogicalOr => u64::from(left != 0 || right != 0),
    };
    Some(value)
}

fn shift_amount(value: u64) -> u32 {
    u32::try_from(value & 63).unwrap_or(0)
}

pub fn fold_unary(op: UnaryOp, value: u64, ty: &Ty) -> Option<u64> {
    if is_float(ty) {
        return None;
    }
    match op {
        UnaryOp::Negate => Some(value.wrapping_neg()),
        UnaryOp::Not => Some(u64::from(value == 0)),
        UnaryOp::BitNot => Some(!value),
        UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => Some(value),
    }
}

pub fn fold_cast(value: u64, source: &Ty, target: &Ty) -> Option<u64> {
    if is_float(source) || is_float(target) {
        return None;
    }
    match target {
        Ty::Bool => Some(u64::from(value != 0)),
        Ty::Int(kind) => Some(truncate(value, *kind)),
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) => Some(value),
        _ => None,
    }
}

pub fn truncate(value: u64, kind: IntKind) -> u64 {
    let bits = kind.bits();
    if bits >= 64 {
        return value;
    }
    if kind.is_signed() {
        let shift = 64_u32.saturating_sub(bits);
        value
            .wrapping_shl(shift)
            .cast_signed()
            .wrapping_shr(shift)
            .cast_unsigned()
    } else {
        let mask = 1_u64
            .checked_shl(bits)
            .map_or(u64::MAX, |shifted| shifted.wrapping_sub(1));
        value & mask
    }
}

fn vreg_ty(function: &MirFunction, reg: MirVReg) -> &Ty {
    function
        .vregs
        .get(reg.index())
        .map_or(&Ty::Any, |info| &info.ty)
}

pub fn const_instr(dest: MirVReg, value: u64) -> MirInstr {
    MirInstr::Const {
        dest,
        value: MirConst::Int(value),
    }
}

pub fn fold_constants(function: &mut MirFunction) {
    let count = function.blocks.len();
    for index in 0..count {
        let mut block = std::mem::replace(
            &mut function.blocks[index],
            MirBlock {
                instrs: Vec::new(),
                terminator: None,
            },
        );
        let consts = fold_block(&mut block, function);
        function.blocks[index] = block;
        fold_branch(function, index, &consts);
    }
}

fn fold_branch(function: &mut MirFunction, index: usize, consts: &HashMap<MirVReg, u64>) {
    let Some(MirTerminator::Branch {
        condition,
        then_block,
        else_block,
    }) = function
        .blocks
        .get(index)
        .and_then(|block| block.terminator.clone())
    else {
        return;
    };
    let Some(value) = consts.get(&condition).copied() else {
        return;
    };
    let target = if value == 0 { else_block } else { then_block };
    if let Some(block) = function.blocks.get_mut(index) {
        block.terminator = Some(MirTerminator::Goto(target));
    }
}

fn fold_block(block: &mut MirBlock, function: &MirFunction) -> HashMap<MirVReg, u64> {
    let mut consts = HashMap::new();
    let mut instrs = Vec::with_capacity(block.instrs.len());
    for instr in block.instrs.drain(..) {
        instrs.push(fold_instr(instr, &mut consts, function));
    }
    block.instrs = instrs;
    consts
}

fn fold_instr(
    instr: MirInstr,
    consts: &mut HashMap<MirVReg, u64>,
    function: &MirFunction,
) -> MirInstr {
    match instr {
        MirInstr::Const { dest, value } => {
            set_const(consts, dest, const_u64(&value));
            MirInstr::Const { dest, value }
        }
        MirInstr::Copy { dest, source } => {
            let value = consts.get(&source).copied();
            set_const(consts, dest, value);
            value.map_or(MirInstr::Copy { dest, source }, |bits| {
                const_instr(dest, bits)
            })
        }
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => fold_binary_instr(dest, op, left, right, consts, function),
        MirInstr::Unary { dest, op, operand } => {
            let value = consts.get(&operand).copied();
            let ty = vreg_ty(function, operand);
            let no_op = matches!(
                op,
                UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference
            );
            let folded = if no_op {
                value
            } else {
                value.and_then(|bits| fold_unary(op, bits, ty))
            };
            set_const(consts, dest, folded);
            let fallback = if no_op {
                MirInstr::Copy {
                    dest,
                    source: operand,
                }
            } else {
                MirInstr::Unary { dest, op, operand }
            };
            folded.map_or(fallback, |bits| const_instr(dest, bits))
        }
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => fold_select(dest, condition, then_value, else_value, consts),
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => {
            let value = consts.get(&operand).copied();
            let source = vreg_ty(function, operand);
            let folded = value.and_then(|bits| fold_cast(bits, source, &target));
            if let Some(bits) = folded {
                set_const(consts, dest, Some(bits));
                const_instr(dest, bits)
            } else {
                set_const(consts, dest, None);
                MirInstr::Cast {
                    dest,
                    operand,
                    target,
                }
            }
        }
        other => {
            forget_dest(consts, &other);
            other
        }
    }
}

fn fold_binary_instr(
    dest: MirVReg,
    op: BinaryOp,
    left: MirVReg,
    right: MirVReg,
    consts: &mut HashMap<MirVReg, u64>,
    function: &MirFunction,
) -> MirInstr {
    let left_value = consts.get(&left).copied();
    let right_value = consts.get(&right).copied();
    let ty = vreg_ty(function, left);
    let folded = match (left_value, right_value) {
        (Some(a), Some(b)) => fold_binary(op, a, b, ty),
        _ => None,
    };
    if let Some(bits) = folded {
        set_const(consts, dest, Some(bits));
        return const_instr(dest, bits);
    }
    let simplified = simplify_binary(op, dest, left, right, left_value, right_value, ty);
    forget_dest(consts, &simplified);
    if let MirInstr::Const {
        dest: target,
        value: MirConst::Int(bits),
    } = &simplified
    {
        consts.insert(*target, *bits);
    }
    simplified
}

pub fn set_const(consts: &mut HashMap<MirVReg, u64>, dest: MirVReg, value: Option<u64>) {
    if let Some(bits) = value {
        consts.insert(dest, bits);
    } else {
        consts.remove(&dest);
    }
}

fn forget_dest(consts: &mut HashMap<MirVReg, u64>, instr: &MirInstr) {
    if let Some(dest) = defined_vreg(instr) {
        consts.remove(&dest);
    }
}
