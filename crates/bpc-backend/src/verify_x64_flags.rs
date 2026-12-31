use crate::verify_x64::Width;
use crate::x64::Cond;
use bpc_mir::symbolic::{Arena, Bv, Lit};

#[derive(Clone, Copy, Debug)]
pub struct Flags {
    pub zf: Lit,
    pub sf: Lit,
    pub of: Lit,
    pub cf: Lit,
    pub pf: Lit,
}

impl Flags {
    pub fn cleared() -> Self {
        Self {
            zf: Lit::FALSE,
            sf: Lit::FALSE,
            of: Lit::FALSE,
            cf: Lit::FALSE,
            pf: Lit::FALSE,
        }
    }

    pub fn unknown(arena: &mut Arena) -> Self {
        Self {
            zf: arena.var(),
            sf: arena.var(),
            of: arena.var(),
            cf: arena.var(),
            pf: arena.var(),
        }
    }
}

pub fn truncate(arena: &mut Arena, value: &Bv, width: Width) -> Bv {
    if width == Width::W64 {
        return value.clone();
    }
    let mask = arena.bv_const_width(width.mask());
    arena.bv_and(value, &mask)
}

pub fn merge_low(arena: &mut Arena, old: &Bv, value: &Bv, width: Width) -> Bv {
    let mask = width.mask();
    let low = arena.bv_and(value, &arena.bv_const_width(mask));
    if width == Width::W64 {
        return low;
    }
    let keep = arena.bv_and(old, &arena.bv_const_width(!mask));
    arena.bv_or(&keep, &low)
}

pub fn sign_bit(value: &Bv, width: Width) -> Lit {
    let index = width.bits().saturating_sub(1);
    value.bits[index]
}

fn parity(arena: &mut Arena, value: &Bv) -> Lit {
    let mut odd = Lit::FALSE;
    for bit in value.bits.iter().take(8) {
        odd = arena.xor(odd, *bit);
    }
    odd.not()
}

fn zero_test(arena: &mut Arena, value: &Bv) -> Lit {
    let zero = arena.bv_const_width(0);
    arena.bv_equal(value, &zero)
}

fn apply_result_flags(arena: &mut Arena, flags: &mut Flags, result: &Bv, width: Width) {
    flags.zf = zero_test(arena, result);
    flags.sf = sign_bit(result, width);
    flags.pf = parity(arena, result);
}

pub fn set_add_flags(
    arena: &mut Arena,
    flags: &mut Flags,
    left: &Bv,
    right: &Bv,
    result: &Bv,
    width: Width,
) {
    let a = truncate(arena, left, width);
    let b = truncate(arena, right, width);
    let r = truncate(arena, result, width);
    flags.cf = arena.bv_ult(&r, &a);
    let a_sign = sign_bit(&a, width);
    let b_sign = sign_bit(&b, width);
    let r_sign = sign_bit(&r, width);
    let left_overflow = arena.xor(a_sign, r_sign);
    let right_overflow = arena.xor(b_sign, r_sign);
    flags.of = arena.and(left_overflow, right_overflow);
    apply_result_flags(arena, flags, &r, width);
}

pub fn set_sub_flags(
    arena: &mut Arena,
    flags: &mut Flags,
    left: &Bv,
    right: &Bv,
    result: &Bv,
    width: Width,
) {
    let a = truncate(arena, left, width);
    let b = truncate(arena, right, width);
    let r = truncate(arena, result, width);
    flags.cf = arena.bv_ult(&a, &b);
    let a_sign = sign_bit(&a, width);
    let b_sign = sign_bit(&b, width);
    let r_sign = sign_bit(&r, width);
    let signs_differ = arena.xor(a_sign, b_sign);
    let result_differs = arena.xor(a_sign, r_sign);
    flags.of = arena.and(signs_differ, result_differs);
    apply_result_flags(arena, flags, &r, width);
}

pub fn set_logic_flags(
    arena: &mut Arena,
    flags: &mut Flags,
    result: &Bv,
    width: Width,
) {
    let r = truncate(arena, result, width);
    flags.cf = Lit::FALSE;
    flags.of = Lit::FALSE;
    apply_result_flags(arena, flags, &r, width);
}

pub fn set_shift_flags(
    arena: &mut Arena,
    flags: &mut Flags,
    result: &Bv,
    width: Width,
    carry: Lit,
    overflow: Lit,
) {
    let r = truncate(arena, result, width);
    apply_result_flags(arena, flags, &r, width);
    flags.cf = carry;
    flags.of = overflow;
}

pub fn eval_cond(arena: &mut Arena, cond: Cond, flags: &Flags) -> Lit {
    let less = arena.xor(flags.sf, flags.of);
    match cond {
        Cond::Equal => flags.zf,
        Cond::NotEqual => flags.zf.not(),
        Cond::Sign => flags.sf,
        Cond::NotSign => flags.sf.not(),
        Cond::Overflow => flags.of,
        Cond::NoOverflow => flags.of.not(),
        Cond::Parity => flags.pf,
        Cond::NotParity => flags.pf.not(),
        Cond::Below => flags.cf,
        Cond::AboveEqual => flags.cf.not(),
        Cond::BelowEqual => arena.or(flags.cf, flags.zf),
        Cond::Above => arena.and(flags.cf.not(), flags.zf.not()),
        Cond::Less => less,
        Cond::GreaterEqual => less.not(),
        Cond::LessEqual => arena.or(flags.zf, less),
        Cond::Greater => arena.and(flags.zf.not(), less.not()),
    }
}
