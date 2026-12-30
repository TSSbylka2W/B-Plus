pub fn gf_mul8(left: u8, right: u8) -> u8 {
    let mut a = left;
    let mut b = right;
    let mut product = 0_u8;
    let mut index = 0;
    while index < 8 {
        if b & 1 != 0 {
            product ^= a;
        }
        let high = a & 0x80;
        a <<= 1;
        if high != 0 {
            a ^= 0x1b;
        }
        b >>= 1;
        index += 1;
    }
    product
}

pub fn gf_pow8(base: u8, exponent: u32) -> u8 {
    let mut result = 1_u8;
    let mut power = base;
    let mut exp = exponent;
    while exp > 0 {
        if exp & 1 != 0 {
            result = gf_mul8(result, power);
        }
        power = gf_mul8(power, power);
        exp >>= 1;
    }
    result
}

pub fn gf_inv8(value: u8) -> u8 {
    if value == 0 {
        0
    } else {
        gf_pow8(value, 254)
    }
}
