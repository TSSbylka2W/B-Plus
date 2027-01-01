use crate::verify_x64::{UnaryOp, Width, X64Error};
use crate::verify_x64_exec::{Machine, RAX, RCX, RDX, operand, read_reg, write_reg};
use crate::verify_x64_flags::{
    Flags, eval_cond, merge_low, set_add_flags, set_shift_flags, set_sub_flags, sign_bit, truncate,
};
use crate::x64::Shift;
use bpc_mir::symbolic::{Arena, Bv, Lit};

pub fn shift_step(
    arena: &mut Arena,
    state: &mut Machine,
    shift: Shift,
    dest: u8,
    width: Width,
    count: u8,
) -> Result<(), X64Error> {
    let mask = if width == Width::W64 { 63 } else { 31 };
    let amount = count & mask;
    if amount == 0 {
        return Ok(());
    }
    let original = operand(arena, state, dest, width)?;
    let amount_bv = arena.bv_const_width(u64::from(amount));
    let result = match shift {
        Shift::Left => arena.bv_shl(&original, &amount_bv),
        Shift::RightLogical => arena.bv_lshr(&original, &amount_bv),
        Shift::RightArithmetic => arena.bv_ashr(&original, &amount_bv),
    };
    let result = truncate(arena, &result, width);
    let bits = width.bits();
    let shift_amount = usize::from(amount);
    let carry = if shift_amount <= bits {
        match shift {
            Shift::Left => original.bits[bits - shift_amount],
            Shift::RightLogical | Shift::RightArithmetic => original.bits[shift_amount - 1],
        }
    } else {
        Lit::FALSE
    };
    let result_sign = sign_bit(&result, width);
    let overflow = if shift_amount == 1 {
        match shift {
            Shift::Left => arena.xor(result_sign, carry),
            Shift::RightLogical => sign_bit(&original, width),
            Shift::RightArithmetic => Lit::FALSE,
        }
    } else {
        arena.var()
    };
    set_shift_flags(arena, &mut state.flags, &result, width, carry, overflow);
    write_reg(arena, state, dest, width, &result)
}

pub fn dynamic_shift(
    arena: &mut Arena,
    state: &mut Machine,
    shift: Shift,
    dest: u8,
    width: Width,
) -> Result<(), X64Error> {
    let original = operand(arena, state, dest, width)?;
    let count = read_reg(state, RCX)?;
    let mask = if width == Width::W64 { 63 } else { 31 };
    let masked = arena.bv_and(&count, &arena.bv_const_width(mask));
    let result = match shift {
        Shift::Left => arena.bv_shl(&original, &masked),
        Shift::RightLogical => arena.bv_lshr(&original, &masked),
        Shift::RightArithmetic => arena.bv_ashr(&original, &masked),
    };
    let result = truncate(arena, &result, width);
    state.flags = Flags::unknown(arena);
    write_reg(arena, state, dest, width, &result)
}

fn unary_mul_div(
    arena: &mut Arena,
    state: &mut Machine,
    op: UnaryOp,
    dest: u8,
    width: Width,
) -> Result<(), X64Error> {
    if width != Width::W64 {
        return Err(X64Error::UnsupportedOpcode);
    }
    let value = operand(arena, state, dest, width)?;
    if op == UnaryOp::Mul {
        let rax = read_reg(state, RAX)?;
        let result = arena.bv_mul(&rax, &value);
        state.regs[usize::from(RAX)] = result;
        state.regs[usize::from(RDX)] = arena.bv_var();
        state.flags = Flags::unknown(arena);
        return Ok(());
    }
    let rax = read_reg(state, RAX)?;
    let rdx = read_reg(state, RDX)?;
    let nonzero = arena.bv_nonzero(&value);
    if nonzero != Lit::TRUE {
        state.assumptions.push(nonzero);
    }
    let high_ok = if op == UnaryOp::Div {
        arena.bv_equal(&rdx, &arena.bv_const_width(0))
    } else {
        let sign = rax.bits[63];
        arena.bv_equal(&rdx, &Bv { bits: [sign; 64] })
    };
    if high_ok != Lit::TRUE {
        state.assumptions.push(high_ok);
    }
    let (quotient, remainder) = if op == UnaryOp::Div {
        arena.bv_udivrem(&rax, &value)
    } else {
        arena.bv_sdivrem(&rax, &value)
    };
    state.regs[usize::from(RAX)] = quotient;
    state.regs[usize::from(RDX)] = remainder;
    state.flags = Flags::unknown(arena);
    Ok(())
}

pub fn unary_step(
    arena: &mut Arena,
    state: &mut Machine,
    op: UnaryOp,
    dest: u8,
    width: Width,
) -> Result<(), X64Error> {
    if matches!(op, UnaryOp::Mul | UnaryOp::Div | UnaryOp::Idiv) {
        return unary_mul_div(arena, state, op, dest, width);
    }
    let value = operand(arena, state, dest, width)?;
    match op {
        UnaryOp::Not => {
            let result = arena.bv_not(&value);
            let result = truncate(arena, &result, width);
            write_reg(arena, state, dest, width, &result)
        }
        UnaryOp::Neg => {
            let zero = arena.bv_const_width(0);
            let result = arena.bv_sub(&zero, &value);
            let result = truncate(arena, &result, width);
            set_sub_flags(arena, &mut state.flags, &zero, &value, &result, width);
            write_reg(arena, state, dest, width, &result)
        }
        UnaryOp::Inc | UnaryOp::Dec => {
            let one = arena.bv_const_width(1);
            let saved_cf = state.flags.cf;
            let result = if op == UnaryOp::Inc {
                let result = arena.bv_add(&value, &one);
                let result = truncate(arena, &result, width);
                set_add_flags(arena, &mut state.flags, &value, &one, &result, width);
                result
            } else {
                let result = arena.bv_sub(&value, &one);
                let result = truncate(arena, &result, width);
                set_sub_flags(arena, &mut state.flags, &value, &one, &result, width);
                result
            };
            state.flags.cf = saved_cf;
            write_reg(arena, state, dest, width, &result)
        }
        _ => Err(X64Error::UnsupportedOpcode),
    }
}

pub fn step_setcc(
    arena: &mut Arena,
    state: &mut Machine,
    cond: crate::x64::Cond,
    dest: u8,
) -> Result<(), X64Error> {
    let condition = eval_cond(arena, cond, &state.flags);
    let value = arena.bv_bool(condition);
    let old = read_reg(state, dest)?;
    let merged = merge_low(arena, &old, &value, Width::W8);
    let slot = state
        .regs
        .get_mut(usize::from(dest))
        .ok_or(X64Error::MissingOperand)?;
    *slot = merged;
    Ok(())
}

pub fn step_cmov(
    arena: &mut Arena,
    state: &mut Machine,
    cond: crate::x64::Cond,
    dest: u8,
    src: u8,
    width: Width,
) -> Result<(), X64Error> {
    let condition = eval_cond(arena, cond, &state.flags);
    let old = read_reg(state, dest)?;
    let source = operand(arena, state, src, width)?;
    let replacement = match width {
        Width::W32 => truncate(arena, &source, Width::W32),
        Width::W16 | Width::W8 => merge_low(arena, &old, &source, width),
        Width::W64 => source,
    };
    let chosen = arena.bv_ite(condition, &replacement, &old);
    let slot = state
        .regs
        .get_mut(usize::from(dest))
        .ok_or(X64Error::MissingOperand)?;
    *slot = chosen;
    Ok(())
}
