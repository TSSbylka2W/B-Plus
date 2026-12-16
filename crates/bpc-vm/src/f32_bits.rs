fn to_u32(value: u64) -> u32 {
    u32::try_from(value & 0xFFFF_FFFF).unwrap_or(0)
}

fn round_shift(value: u64, shift: u32) -> (u64, bool) {
    if shift == 0 {
        return (value, false);
    }
    let base = value >> shift;
    let mask = (1_u64 << shift) - 1;
    let remainder = value & mask;
    let half = 1_u64 << (shift - 1);
    let round_up = remainder > half || (remainder == half && base & 1 == 1);
    (base, round_up)
}

fn split_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(0)
}

pub fn from_f64_bits(bits: u64) -> u32 {
    let sign = (bits >> 63) & 1;
    let exp = (bits >> 52) & 0x7FF;
    let frac = bits & 0x000F_FFFF_FFFF_FFFF;
    let sign32 = sign << 31;
    if exp == 0x7FF {
        if frac == 0 {
            return to_u32(sign32 | 0x7F80_0000);
        }
        let payload = ((frac >> 29) & 0x7F_FFFF) | 1;
        return to_u32(sign32 | 0x7F80_0000 | payload);
    }
    if exp == 0 {
        return to_u32(sign32);
    }
    let mut unbiased = split_i64(exp) - 1023;
    let mantissa = frac | 0x0010_0000_0000_0000;
    let (field, fraction) = if unbiased >= -126 {
        if unbiased > 127 {
            return to_u32(sign32 | 0x7F80_0000);
        }
        let (mut mantissa32, round_up) = round_shift(mantissa, 29);
        if round_up {
            mantissa32 += 1;
        }
        if mantissa32 >= (1 << 24) {
            mantissa32 >>= 1;
            unbiased += 1;
            if unbiased > 127 {
                return to_u32(sign32 | 0x7F80_0000);
            }
        }
        let field = unbiased + 127;
        (field, mantissa32 - (1 << 23))
    } else {
        let shift = 926 - split_i64(exp);
        if shift >= 54 {
            (0, 0)
        } else {
            let amount = u32::try_from(shift).unwrap_or(0);
            let (mut scaled, round_up) = round_shift(mantissa, amount);
            if round_up {
                scaled += 1;
            }
            if scaled >= (1 << 23) {
                (1, scaled - (1 << 23))
            } else {
                (0, scaled)
            }
        }
    };
    let exponent = u64::try_from(field).unwrap_or(0) << 23;
    to_u32(sign32 | exponent | fraction)
}

#[cfg(test)]
mod tests {
    use super::from_f64_bits;

    #[test]
    fn converts_normal_values_and_rounds() {
        assert_eq!(from_f64_bits(1.5_f64.to_bits()), 0x3FC0_0000);
        assert_eq!(from_f64_bits(2.25_f64.to_bits()), 0x4010_0000);
        assert_eq!(from_f64_bits(0.1_f64.to_bits()), 0.1_f32.to_bits());
        assert_eq!(from_f64_bits(1.0e-40_f64.to_bits()), 71_362);
        assert_eq!(from_f64_bits(1.0e-50_f64.to_bits()), 0);
        assert_eq!(from_f64_bits((-2.5_f64).to_bits()), (-2.5_f32).to_bits());
        assert_eq!(
            from_f64_bits(f64::INFINITY.to_bits()),
            f32::INFINITY.to_bits()
        );
        assert_eq!(from_f64_bits(f64::NAN.to_bits()) & 0x7F80_0000, 0x7F80_0000);
    }
}
