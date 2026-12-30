use crate::spike7d::{BitPlane256, PLANE_WORDS};

pub const DEGREE: usize = 256;
pub const REDUCTION_POLY: u64 = 0x425;

pub const fn gf_zero() -> BitPlane256 {
    BitPlane256::empty()
}

pub fn gf_one() -> BitPlane256 {
    gf_from_u64(1)
}

pub fn gf_from_u64(value: u64) -> BitPlane256 {
    BitPlane256::from_words([value, 0, 0, 0])
}

pub fn gf_x() -> BitPlane256 {
    gf_from_u64(2)
}

pub fn gf_add(left: BitPlane256, right: BitPlane256) -> BitPlane256 {
    let l = left.words();
    let r = right.words();
    let mut words = [0_u64; PLANE_WORDS];
    for (index, slot) in words.iter_mut().enumerate() {
        *slot = l[index] ^ r[index];
    }
    BitPlane256::from_words(words)
}

pub fn xtime(value: BitPlane256) -> BitPlane256 {
    let words = value.words();
    let carry = words[3] >> 63;
    let mask = carry.wrapping_neg();
    let low = (words[0] << 1) ^ (REDUCTION_POLY & mask);
    let next_one = (words[1] << 1) | (words[0] >> 63);
    let next_two = (words[2] << 1) | (words[1] >> 63);
    let next_three = (words[3] << 1) | (words[2] >> 63);
    BitPlane256::from_words([low, next_one, next_two, next_three])
}

fn bit_at(value: &BitPlane256, bit: usize) -> bool {
    let word = *value.words().get(bit / 64).unwrap_or(&0);
    (word >> (bit % 64)) & 1 == 1
}

pub fn gf_mul(left: BitPlane256, right: BitPlane256) -> BitPlane256 {
    let mut out = BitPlane256::empty();
    for bit in (0..DEGREE).rev() {
        out = xtime(out);
        if bit_at(&right, bit) {
            out = gf_add(out, left);
        }
    }
    out
}

pub fn gf_square(value: BitPlane256) -> BitPlane256 {
    gf_mul(value, value)
}

pub fn gf_pow(value: BitPlane256, exponent: u64) -> BitPlane256 {
    let mut result = gf_one();
    let mut base = value;
    let mut remaining = exponent;
    while remaining != 0 {
        if remaining & 1 == 1 {
            result = gf_mul(result, base);
        }
        base = gf_square(base);
        remaining >>= 1;
    }
    result
}

pub fn gf_inv(value: BitPlane256) -> Option<BitPlane256> {
    if value == gf_zero() {
        return None;
    }
    let mut result = gf_one();
    let mut base = value;
    for bit in 0..DEGREE {
        if bit > 0 {
            result = gf_mul(result, base);
        }
        base = gf_square(base);
    }
    Some(result)
}

pub fn gf_div(left: BitPlane256, right: BitPlane256) -> Option<BitPlane256> {
    Some(gf_mul(left, gf_inv(right)?))
}

pub fn gf_is_zero(value: BitPlane256) -> bool {
    value == BitPlane256::empty()
}

#[cfg(test)]
#[path = "galois256_tests.rs"]
mod tests;
