use crate::opt_lattice::{Fact, KnownBits};
use bpc_parser::ast::BinaryOp;

pub fn binary_bits(op: BinaryOp, left: Fact, right: Fact) -> KnownBits {
    if let (Some(a), Some(b)) = (left.exact(), right.exact())
        && let Some(value) = crate::opt_const::fold_binary(op, a, b, &bpc_typecheck::Ty::Any)
    {
        return KnownBits::constant(value);
    }
    match op {
        BinaryOp::Add => add_bits(left.bits, right.bits),
        BinaryOp::Subtract => subtract_bits(left.bits, right.bits),
        BinaryOp::Multiply => multiply_bits(left, right),
        BinaryOp::BitAnd => KnownBits {
            zeros: left.bits.zeros | right.bits.zeros,
            ones: left.bits.ones & right.bits.ones,
        },
        BinaryOp::BitOr => KnownBits {
            zeros: left.bits.zeros & right.bits.zeros,
            ones: left.bits.ones | right.bits.ones,
        },
        BinaryOp::BitXor => KnownBits {
            zeros: (left.bits.zeros & right.bits.zeros) | (left.bits.ones & right.bits.ones),
            ones: (left.bits.zeros & right.bits.ones) | (left.bits.ones & right.bits.zeros),
        },
        BinaryOp::ShiftLeft => shift_left_bits(left.bits, right),
        BinaryOp::ShiftRight => shift_right_bits(left.bits, right),
        BinaryOp::Remainder => remainder_bits(left, right),
        _ => KnownBits::top(),
    }
}

fn multiply_bits(left: Fact, right: Fact) -> KnownBits {
    if left.bits.is_zero() || right.bits.is_zero() {
        return KnownBits::constant(0);
    }
    if let Some(value) = right.exact() {
        return multiply_const(left.bits, value);
    }
    if let Some(value) = left.exact() {
        return multiply_const(right.bits, value);
    }
    KnownBits::top()
}

fn multiply_const(bits: KnownBits, value: u64) -> KnownBits {
    if value == 0 {
        return KnownBits::constant(0);
    }
    if value.is_power_of_two() {
        let shift = value.trailing_zeros();
        return shift_left_bits(bits, Fact::constant_bits(u64::from(shift)));
    }
    let trailing = value.trailing_zeros();
    let mask = (1_u64 << trailing) - 1;
    KnownBits {
        zeros: mask,
        ones: 0,
    }
}

fn remainder_bits(left: Fact, right: Fact) -> KnownBits {
    let Some(divisor) = right.exact() else {
        return KnownBits::top();
    };
    if divisor == 0 || !divisor.is_power_of_two() {
        return KnownBits::top();
    }
    let mask = divisor - 1;
    KnownBits {
        zeros: left.bits.zeros | !mask,
        ones: left.bits.ones & mask,
    }
}

pub fn shift_amount(right: Fact) -> Option<u32> {
    right
        .exact()
        .map(|value| u32::try_from(value & 63).unwrap_or(0))
}

fn shift_left_bits(bits: KnownBits, right: Fact) -> KnownBits {
    let Some(amount) = shift_amount(right) else {
        return KnownBits::top();
    };
    if amount == 0 {
        return bits;
    }
    let low = (1_u64 << amount) - 1;
    KnownBits {
        zeros: (bits.zeros << amount) | low,
        ones: bits.ones << amount,
    }
}

fn shift_right_bits(bits: KnownBits, right: Fact) -> KnownBits {
    let Some(amount) = shift_amount(right) else {
        return KnownBits::top();
    };
    if amount == 0 {
        return bits;
    }
    let sign_bit = 1_u64 << 63;
    let high = !0_u64 << (64 - amount);
    let sign_one = bits.ones & sign_bit != 0;
    let sign_zero = bits.zeros & sign_bit != 0;
    let zeros = bits.zeros >> amount;
    let ones = bits.ones >> amount;
    if sign_zero {
        return KnownBits {
            zeros: zeros | high,
            ones,
        };
    }
    if sign_one {
        return KnownBits {
            zeros,
            ones: ones | high,
        };
    }
    KnownBits { zeros, ones }
}

fn add_bits(left: KnownBits, right: KnownBits) -> KnownBits {
    let mut zeros = 0_u64;
    let mut ones = 0_u64;
    let mut carry = Some(false);
    for bit in 0..64 {
        let Some(incoming) = carry else {
            break;
        };
        let (Some(a), Some(b)) = (known_bit(left, bit), known_bit(right, bit)) else {
            break;
        };
        let value = a ^ b ^ incoming;
        if value {
            ones |= 1_u64 << bit;
        } else {
            zeros |= 1_u64 << bit;
        }
        carry = Some((a && b) || (incoming && (a || b)));
    }
    KnownBits { zeros, ones }
}

pub fn subtract_bits(left: KnownBits, right: KnownBits) -> KnownBits {
    let mut zeros = 0_u64;
    let mut ones = 0_u64;
    let mut borrow = Some(false);
    for bit in 0..64 {
        let Some(incoming) = borrow else {
            break;
        };
        let (Some(a), Some(b)) = (known_bit(left, bit), known_bit(right, bit)) else {
            break;
        };
        let difference = i8::from(a) - i8::from(b) - i8::from(incoming);
        if difference & 1 != 0 {
            ones |= 1_u64 << bit;
        } else {
            zeros |= 1_u64 << bit;
        }
        borrow = Some(difference < 0);
    }
    KnownBits { zeros, ones }
}

fn known_bit(bits: KnownBits, index: u32) -> Option<bool> {
    let mask = 1_u64 << index;
    if bits.ones & mask != 0 {
        return Some(true);
    }
    if bits.zeros & mask != 0 {
        return Some(false);
    }
    None
}
