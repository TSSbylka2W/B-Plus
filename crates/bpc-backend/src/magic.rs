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
    let extra = 64 - (d - 1).leading_zeros();
    let numerator = 1_u128 << (64 + extra);
    let full = (numerator / u128::from(d)) + 1;
    let magic = u64::try_from(full.checked_sub(1_u128 << 64)?).ok()?;
    Some(Division::Magic {
        magic,
        shift: extra - 1,
    })
}

#[cfg(test)]
fn simulate_unsigned(value: u64, division: Division) -> Option<u64> {
    match division {
        Division::One => Some(value),
        Division::Shift(shift) => Some(value >> shift),
        Division::Magic { magic, shift } => {
            let product = u128::from(value) * u128::from(magic);
            let high = u64::try_from(product >> 64).ok()?;
            let adjusted = value.wrapping_sub(high) >> 1;
            Some(adjusted.wrapping_add(high) >> shift)
        }
    }
}

#[cfg(test)]
pub fn simulate(x: i64, divisor: i64) -> Option<i64> {
    let division = plan(divisor)?;
    match division {
        Division::One => Some(x),
        Division::Shift(shift) => {
            let mask = (1u64 << shift) - 1;
            let bias = (x >> 63).cast_unsigned() & mask;
            let bias = i64::try_from(bias).ok()?;
            Some(x.wrapping_add(bias) >> shift)
        }
        Division::Magic { .. } => {
            let sign = x >> 63;
            let magnitude =
                (x.cast_unsigned() ^ sign.cast_unsigned()).wrapping_sub(sign.cast_unsigned());
            let quotient = simulate_unsigned(magnitude, division)?.cast_signed();
            Some((quotient ^ sign).wrapping_sub(sign))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Division, plan, simulate, simulate_unsigned};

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
    fn matches_unsigned_division_on_full_range() {
        let divisors = [3, 7, 10, 97, 1_000, 1_000_000, 1_000_000_007, i64::MAX];
        let edge = [
            0_u64,
            1,
            2,
            999,
            1_000,
            1_001,
            18_111_410_295_998_405_999,
            (1_u64 << 63) - 1,
            1_u64 << 63,
            u64::MAX - 1,
            u64::MAX,
        ];
        for divisor in divisors {
            let division = plan(divisor);
            assert!(division.is_some());
            if let Some(division) = division {
                for value in edge {
                    assert_eq!(
                        simulate_unsigned(value, division),
                        Some(value / divisor.cast_unsigned()),
                        "value={value} divisor={divisor}"
                    );
                }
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
