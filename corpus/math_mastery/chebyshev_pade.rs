pub fn chebyshev_t(degree: usize, x: i64) -> i64 {
    if degree == 0 {
        return 1;
    }
    if degree == 1 {
        return x;
    }
    let mut previous = 1_i64;
    let mut current = x;
    let mut index = 2_usize;
    while index <= degree {
        let next = 2_i64.wrapping_mul(x).wrapping_mul(current).wrapping_sub(previous);
        previous = current;
        current = next;
        index += 1;
    }
    current
}

pub fn pade_exp_1_1(x: i64) -> (i64, i64) {
    let numerator = 2_i64.wrapping_add(x);
    let denominator = 2_i64.wrapping_sub(x);
    (numerator, denominator)
}

pub fn fixed_sin_poly(x: i64) -> i64 {
    let x2 = x.wrapping_mul(x);
    let x3 = x2.wrapping_mul(x);
    let x5 = x3.wrapping_mul(x2);
    let x7 = x5.wrapping_mul(x2);
    x.wrapping_sub(x3 / 6).wrapping_add(x5 / 120).wrapping_sub(x7 / 5040)
}
