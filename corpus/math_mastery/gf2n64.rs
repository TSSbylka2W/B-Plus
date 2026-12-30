pub const GF64_POLY: u64 = 0x1b;

pub fn gf64_multiply(left: u64, right: u64) -> u64 {
    let mut a = left;
    let mut b = right;
    let mut product = 0_u64;
    let mut index = 0_u32;
    while index < 64 {
        if b & 1 != 0 {
            product ^= a;
        }
        let high = a >> 63;
        a <<= 1;
        if high != 0 {
            a ^= GF64_POLY;
        }
        b >>= 1;
        index += 1;
    }
    product
}

pub fn gf64_pow(base: u64, exponent: u64) -> u64 {
    let mut result = 1_u64;
    let mut power = base;
    let mut exp = exponent;
    while exp > 0 {
        if exp & 1 != 0 {
            result = gf64_multiply(result, power);
        }
        power = gf64_multiply(power, power);
        exp >>= 1;
    }
    result
}

pub fn gf64_inverse(value: u64) -> u64 {
    if value == 0 {
        0
    } else {
        gf64_pow(value, u64::MAX - 1)
    }
}
