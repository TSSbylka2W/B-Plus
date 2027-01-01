use crate::verify_x64::{Inst, Width, X64Error};
use crate::verify_x64_decode::decode;
use crate::verify_x64_flags::{Flags, set_add_flags, set_logic_flags, set_sub_flags, truncate};
use crate::x64::AluOp;
use bpc_mir::symbolic::{Arena, Bv, Lit};

pub const RAX: u8 = 0;
pub const RCX: u8 = 1;
pub const RDX: u8 = 2;
pub const RSP: u8 = 4;
pub const RBP: u8 = 5;

pub struct Machine {
    pub regs: [Bv; 16],
    pub flags: Flags,
    pub assumptions: Vec<Lit>,
    pub halted: bool,
}

impl Machine {
    pub fn new(regs: [Bv; 16]) -> Self {
        Self {
            regs,
            flags: Flags::cleared(),
            assumptions: Vec::new(),
            halted: false,
        }
    }
}

pub fn run(arena: &mut Arena, machine: &mut Machine, bytes: &[u8]) -> Result<Vec<Inst>, X64Error> {
    let instructions = decode(bytes)?;
    for inst in &instructions {
        if machine.halted {
            break;
        }
        step(arena, machine, *inst)?;
    }
    Ok(instructions)
}

pub fn read_reg(state: &Machine, reg: u8) -> Result<Bv, X64Error> {
    state
        .regs
        .get(usize::from(reg))
        .cloned()
        .ok_or(X64Error::MissingOperand)
}

pub fn operand(arena: &mut Arena, state: &Machine, reg: u8, width: Width) -> Result<Bv, X64Error> {
    let value = read_reg(state, reg)?;
    Ok(truncate(arena, &value, width))
}

pub fn write_reg(
    arena: &mut Arena,
    state: &mut Machine,
    reg: u8,
    width: Width,
    value: &Bv,
) -> Result<(), X64Error> {
    let slot = state
        .regs
        .get_mut(usize::from(reg))
        .ok_or(X64Error::MissingOperand)?;
    let updated = match width {
        Width::W64 => value.clone(),
        Width::W32 => truncate(arena, value, Width::W32),
        Width::W16 | Width::W8 => crate::verify_x64_flags::merge_low(arena, slot, value, width),
    };
    *slot = updated;
    Ok(())
}

pub fn imm_bv(arena: &mut Arena, imm: i64, width: Width) -> Bv {
    let value = arena.bv_const_width(imm.cast_unsigned());
    truncate(arena, &value, width)
}

pub fn apply_alu(
    arena: &mut Arena,
    flags: &mut Flags,
    op: AluOp,
    left: &Bv,
    right: &Bv,
    width: Width,
) -> Bv {
    match op {
        AluOp::Add => {
            let result = arena.bv_add(left, right);
            let result = truncate(arena, &result, width);
            set_add_flags(arena, flags, left, right, &result, width);
            result
        }
        AluOp::Subtract | AluOp::Compare => {
            let result = arena.bv_sub(left, right);
            let result = truncate(arena, &result, width);
            set_sub_flags(arena, flags, left, right, &result, width);
            result
        }
        AluOp::And => {
            let result = arena.bv_and(left, right);
            let result = truncate(arena, &result, width);
            set_logic_flags(arena, flags, &result, width);
            result
        }
        AluOp::Or => {
            let result = arena.bv_or(left, right);
            let result = truncate(arena, &result, width);
            set_logic_flags(arena, flags, &result, width);
            result
        }
        AluOp::Xor => {
            let result = arena.bv_xor(left, right);
            let result = truncate(arena, &result, width);
            set_logic_flags(arena, flags, &result, width);
            result
        }
    }
}

pub fn sign_extend_value(value: &Bv, source: Width, target: Width) -> Bv {
    let source_bits = source.bits();
    let target_bits = target.bits();
    let mut result = Bv {
        bits: [Lit::FALSE; 64],
    };
    for (index, bit) in result.bits.iter_mut().enumerate().take(source_bits.min(64)) {
        *bit = value.bits[index];
    }
    let sign = value.bits[source_bits.saturating_sub(1)];
    for (index, bit) in result.bits.iter_mut().enumerate().take(target_bits.min(64)) {
        if index >= source_bits {
            *bit = sign;
        }
    }
    result
}

pub fn zero_extend_value(value: &Bv, source: Width, target: Width) -> Bv {
    let mut result = Bv {
        bits: [Lit::FALSE; 64],
    };
    let limit = source.bits().min(target.bits()).min(64);
    for (index, bit) in result.bits.iter_mut().enumerate().take(limit) {
        *bit = value.bits[index];
    }
    result
}

fn step(arena: &mut Arena, state: &mut Machine, inst: Inst) -> Result<(), X64Error> {
    match inst {
        Inst::Alu {
            op,
            dest,
            src,
            width,
        } => {
            let left = operand(arena, state, dest, width)?;
            let right = operand(arena, state, src, width)?;
            finish_alu(arena, state, op, dest, width, &left, &right)
        }
        Inst::AluImm {
            op,
            dest,
            imm,
            width,
        } => {
            let left = operand(arena, state, dest, width)?;
            let right = imm_bv(arena, imm, width);
            finish_alu(arena, state, op, dest, width, &left, &right)
        }
        Inst::Mov { dest, src, width } => {
            let value = operand(arena, state, src, width)?;
            write_reg(arena, state, dest, width, &value)
        }
        Inst::MovImm { dest, value, width } => {
            let constant = arena.bv_const_width(value);
            write_reg(arena, state, dest, width, &constant)
        }
        Inst::Imul { dest, src, width } => {
            let left = operand(arena, state, dest, width)?;
            let right = operand(arena, state, src, width)?;
            let result = arena.bv_mul(&left, &right);
            let result = truncate(arena, &result, width);
            write_reg(arena, state, dest, width, &result)?;
            state.flags = Flags::unknown(arena);
            Ok(())
        }
        Inst::ShiftImm {
            shift,
            dest,
            count,
            width,
        } => crate::verify_x64_ops::shift_step(arena, state, shift, dest, width, count),
        Inst::ShiftCl { shift, dest, width } => {
            crate::verify_x64_ops::dynamic_shift(arena, state, shift, dest, width)
        }
        Inst::Unary { op, dest, width } => {
            crate::verify_x64_ops::unary_step(arena, state, op, dest, width)
        }
        Inst::Test { left, right, width } => step_test(arena, state, left, right, width),
        Inst::TestImm { dest, imm, width } => step_test_imm(arena, state, dest, imm, width),
        Inst::Setcc { cond, dest } => crate::verify_x64_ops::step_setcc(arena, state, cond, dest),
        Inst::Cmov {
            cond,
            dest,
            src,
            width,
        } => crate::verify_x64_ops::step_cmov(arena, state, cond, dest, src, width),
        Inst::Movzx {
            dest,
            src,
            source,
            target,
        } => step_extend(arena, state, dest, src, source, target, false),
        Inst::Movsx {
            dest,
            src,
            source,
            target,
        } => step_extend(arena, state, dest, src, source, target, true),
        Inst::Cqo => {
            let rax = read_reg(state, RAX)?;
            let sign = rax.bits[63];
            state.regs[usize::from(RDX)] = Bv { bits: [sign; 64] };
            Ok(())
        }
        Inst::Push(_) | Inst::Pop(_) => step_stack(arena, state, matches!(inst, Inst::Push(_))),
        Inst::Leave => {
            state.regs[usize::from(RSP)] = read_reg(state, RBP)?;
            Ok(())
        }
        Inst::Ret | Inst::Ud2 => {
            state.halted = true;
            Ok(())
        }
        Inst::Nop => Ok(()),
    }
}

fn finish_alu(
    arena: &mut Arena,
    state: &mut Machine,
    op: AluOp,
    dest: u8,
    width: Width,
    left: &Bv,
    right: &Bv,
) -> Result<(), X64Error> {
    let result = apply_alu(arena, &mut state.flags, op, left, right, width);
    if op == AluOp::Compare {
        Ok(())
    } else {
        write_reg(arena, state, dest, width, &result)
    }
}

fn step_test(
    arena: &mut Arena,
    state: &mut Machine,
    left: u8,
    right: u8,
    width: Width,
) -> Result<(), X64Error> {
    let a = operand(arena, state, left, width)?;
    let b = operand(arena, state, right, width)?;
    let result = arena.bv_and(&a, &b);
    set_logic_flags(arena, &mut state.flags, &result, width);
    Ok(())
}

fn step_test_imm(
    arena: &mut Arena,
    state: &mut Machine,
    dest: u8,
    imm: i64,
    width: Width,
) -> Result<(), X64Error> {
    let a = operand(arena, state, dest, width)?;
    let b = imm_bv(arena, imm, width);
    let result = arena.bv_and(&a, &b);
    set_logic_flags(arena, &mut state.flags, &result, width);
    Ok(())
}

fn step_extend(
    arena: &mut Arena,
    state: &mut Machine,
    dest: u8,
    src: u8,
    source: Width,
    target: Width,
    signed: bool,
) -> Result<(), X64Error> {
    let value = operand(arena, state, src, source)?;
    let extended = if signed {
        sign_extend_value(&value, source, target)
    } else {
        zero_extend_value(&value, source, target)
    };
    write_reg(arena, state, dest, target, &extended)
}

fn step_stack(arena: &mut Arena, state: &mut Machine, push: bool) -> Result<(), X64Error> {
    let stack = read_reg(state, RSP)?;
    let eight = arena.bv_const_width(8);
    let updated = if push {
        arena.bv_sub(&stack, &eight)
    } else {
        arena.bv_add(&stack, &eight)
    };
    state.regs[usize::from(RSP)] = updated;
    Ok(())
}
