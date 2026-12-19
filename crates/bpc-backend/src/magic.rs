#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Division {
    One,
    Shift(u32),
    Magic { magic: u64, shift: u32 },
}

pub fn plan(divisor: i64) -> Option<Division> {
    if divisor <= 0 {
        return None;
    }
    if divisor == 1 {
        return Some(Division::One);
    }
    let d = divisor.cast_unsigned();
    if d.is_power_of_two() {
        return Some(Division::Shift(d.trailing_zeros()));
    }
    let shift = d.ilog2();
    let numerator = 1u128 << (64 + shift);
    let magic = (numerator + u128::from(d) - 1) / u128::from(d);
    Some(Division::Magic {
        magic: u64::try_from(magic).ok()?,
        shift,
    })
}

#[cfg(test)]
pub fn simulate(x: i64, divisor: i64) -> Option<i64> {
    match plan(divisor)? {
        Division::One => Some(x),
        Division::Shift(shift) => {
            let mask = (1u64 << shift) - 1;
            let bias = (x >> 63).cast_unsigned() & mask;
            let bias = i64::try_from(bias).ok()?;
            Some(x.wrapping_add(bias) >> shift)
        }
        Division::Magic { magic, shift } => {
            let sign = x >> 63;
            let magnitude =
                (x.cast_unsigned() ^ sign.cast_unsigned()).wrapping_sub(sign.cast_unsigned());
            let high = ((u128::from(magnitude) * u128::from(magic)) >> 64) as u64;
            let quotient = (high >> shift).cast_signed();
            Some((quotient ^ sign).wrapping_sub(sign))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Division, plan, simulate};

    fn check(x: i64, divisor: i64) {
        let expected = x / divisor;
        let actual = simulate(x, divisor);
        assert_eq!(actual, Some(expected), "x={x} divisor={divisor}");
    }

    #[test]
    fn plans_power_of_two_and_magic() {
        assert_eq!(plan(1), Some(Division::One));
        assert_eq!(plan(2), Some(Division::Shift(1)));
        assert_eq!(plan(1024), Some(Division::Shift(10)));
        assert_eq!(plan(2_147_483_648), Some(Division::Shift(31)));
        assert_eq!(plan(0), None);
        assert_eq!(plan(-7), None);
        assert!(matches!(plan(3), Some(Division::Magic { .. })));
        assert!(matches!(plan(97), Some(Division::Magic { shift: 6, .. })));
        assert!(matches!(
            plan(1_000_000_007),
            Some(Division::Magic { shift: 29, .. })
        ));
    }

    #[test]
    fn matches_hardware_division_on_edges() {
        let edge = [
            i64::MIN,
            i64::MIN + 1,
            -1_000_000_007,
            -100_000,
            -97,
            -3,
            -2,
            -1,
            0,
            1,
            2,
            3,
            97,
            100_000,
            1_000_000_007,
            i64::MAX - 1,
            i64::MAX,
        ];
        let divisors = [
            2,
            3,
            4,
            7,
            10,
            97,
            1_000,
            100_000,
            1_000_000_007,
            2_147_483_648,
            i64::MAX,
        ];
        for divisor in divisors {
            for value in edge {
                check(value, divisor);
            }
        }
    }

    #[test]
    fn matches_hardware_division_on_pseudorandom_values() {
        let divisors = [
            3,
            5,
            6,
            7,
            13,
            97,
            255,
            256,
            999,
            100_000,
            1_000_000_007,
            9_999_999_937,
        ];
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        for divisor in divisors {
            for _ in 0..4000 {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                check(state.cast_signed(), divisor);
            }
        }
    }
}
