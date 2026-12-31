#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FormulaSeed {
    pub name: &'static str,
    pub signature: &'static str,
    pub source: &'static str,
}

pub const BOUNDARY_POINTS: [i64; 17] = [
    0,
    -1,
    1,
    i64::MIN,
    i64::MAX,
    2,
    4,
    8,
    16,
    32,
    64,
    128,
    256,
    1024,
    1_i64 << 16,
    1_i64 << 32,
    1_i64 << 62,
];

fn arithmetic_seeds() -> Vec<FormulaSeed> {
    vec![
        FormulaSeed {
            name: "add_zero",
            signature: "pub fn add_zero(value: i64) -> i64",
            source: "pub fn add_zero(value: i64) -> i64 {\n    return value + 0\n}\n",
        },
        FormulaSeed {
            name: "sub_zero",
            signature: "pub fn sub_zero(value: i64) -> i64",
            source: "pub fn sub_zero(value: i64) -> i64 {\n    return value - 0\n}\n",
        },
        FormulaSeed {
            name: "mul_one",
            signature: "pub fn mul_one(value: i64) -> i64",
            source: "pub fn mul_one(value: i64) -> i64 {\n    return value * 1\n}\n",
        },
        FormulaSeed {
            name: "even_flag",
            signature: "pub fn even_flag(value: i64) -> bool",
            source: "pub fn even_flag(value: i64) -> bool {\n    if value % 2 == 0 {\n        return true\n    }\n    return false\n}\n",
        },
        FormulaSeed {
            name: "positive_flag",
            signature: "pub fn positive_flag(value: i64) -> bool",
            source: "pub fn positive_flag(value: i64) -> bool {\n    if value > 0 {\n        return true\n    }\n    return false\n}\n",
        },
        FormulaSeed {
            name: "negative_flag",
            signature: "pub fn negative_flag(value: i64) -> bool",
            source: "pub fn negative_flag(value: i64) -> bool {\n    if value < 0 {\n        return true\n    }\n    return false\n}\n",
        },
        FormulaSeed {
            name: "xor_one",
            signature: "pub fn xor_one(value: i64) -> i64",
            source: "pub fn xor_one(value: i64) -> i64 {\n    return value ^ 1\n}\n",
        },
        FormulaSeed {
            name: "parity_mix",
            signature: "pub fn parity_mix(value: i64) -> i64",
            source: "pub fn parity_mix(value: i64) -> i64 {\n    return (value ^ (value >> 1)) & 1\n}\n",
        },
        FormulaSeed {
            name: "popcount_byte",
            signature: "pub fn popcount_byte(value: i64) -> i64",
            source: "pub fn popcount_byte(value: i64) -> i64 {\n    let mut x: i64 = value & 255\n    let mut count: i64 = 0\n    while x != 0 {\n        count += x & 1\n        x >>= 1\n    }\n    return count\n}\n",
        },
        FormulaSeed {
            name: "sat_add_one",
            signature: "pub fn sat_add_one(value: i64) -> i64",
            source: "pub fn sat_add_one(value: i64) -> i64 {\n    if value > i64::MAX - 1 {\n        return i64::MAX\n    }\n    return value + 1\n}\n",
        },
        FormulaSeed {
            name: "sat_sub_one",
            signature: "pub fn sat_sub_one(value: i64) -> i64",
            source: "pub fn sat_sub_one(value: i64) -> i64 {\n    if value < i64::MIN + 1 {\n        return i64::MIN\n    }\n    return value - 1\n}\n",
        },
        FormulaSeed {
            name: "clamp_byte",
            signature: "pub fn clamp_byte(value: i64) -> i64",
            source: "pub fn clamp_byte(value: i64) -> i64 {\n    if value < -128 {\n        return -128\n    }\n    if value > 127 {\n        return 127\n    }\n    return value\n}\n",
        },
    ]
}

fn remaining_seeds() -> Vec<FormulaSeed> {
    vec![
        FormulaSeed {
            name: "abs_safe",
            signature: "pub fn abs_safe(value: i64) -> i64",
            source: "pub fn abs_safe(value: i64) -> i64 {\n    if value == i64::MIN {\n        return i64::MAX\n    }\n    if value < 0 {\n        return -value\n    }\n    return value\n}\n",
        },
        FormulaSeed {
            name: "sign_expr",
            signature: "pub fn sign_expr(value: i64) -> i64",
            source: "pub fn sign_expr(value: i64) -> i64 {\n    if value > 0 {\n        return 1\n    }\n    if value < 0 {\n        return -1\n    }\n    return 0\n}\n",
        },
        FormulaSeed {
            name: "pack_nibbles",
            signature: "pub fn pack_nibbles(value: i64) -> i64",
            source: "pub fn pack_nibbles(value: i64) -> i64 {\n    return ((value & 15) << 8) | ((value >> 4) & 15)\n}\n",
        },
        FormulaSeed {
            name: "low_byte",
            signature: "pub fn low_byte(value: i64) -> i64",
            source: "pub fn low_byte(value: i64) -> i64 {\n    return value & 255\n}\n",
        },
        FormulaSeed {
            name: "clear_high",
            signature: "pub fn clear_high(value: i64) -> i64",
            source: "pub fn clear_high(value: i64) -> i64 {\n    return value & 65535\n}\n",
        },
        FormulaSeed {
            name: "shift_hash",
            signature: "pub fn shift_hash(value: i64) -> i64",
            source: "pub fn shift_hash(value: i64) -> i64 {\n    return value ^ (value >> 32)\n}\n",
        },
        FormulaSeed {
            name: "rotate_low_byte",
            signature: "pub fn rotate_low_byte(value: i64) -> i64",
            source: "pub fn rotate_low_byte(value: i64) -> i64 {\n    return ((value & 127) << 1) | ((value >> 7) & 1)\n}\n",
        },
        FormulaSeed {
            name: "linear_mix",
            signature: "pub fn linear_mix(value: i64) -> i64",
            source: "pub fn linear_mix(value: i64) -> i64 {\n    return (value & 1023) * 3 + 1\n}\n",
        },
        FormulaSeed {
            name: "min_zero",
            signature: "pub fn min_zero(value: i64) -> i64",
            source: "pub fn min_zero(value: i64) -> i64 {\n    if value < 0 {\n        return value\n    }\n    return 0\n}\n",
        },
        FormulaSeed {
            name: "max_zero",
            signature: "pub fn max_zero(value: i64) -> i64",
            source: "pub fn max_zero(value: i64) -> i64 {\n    if value > 0 {\n        return value\n    }\n    return 0\n}\n",
        },
        FormulaSeed {
            name: "half_floor",
            signature: "pub fn half_floor(value: i64) -> i64",
            source: "pub fn half_floor(value: i64) -> i64 {\n    return value / 2\n}\n",
        },
        FormulaSeed {
            name: "is_power_two",
            signature: "pub fn is_power_two(value: i64) -> bool",
            source: "pub fn is_power_two(value: i64) -> bool {\n    if value <= 0 {\n        return false\n    }\n    return (value & (value - 1)) == 0\n}\n",
        },
    ]
}

pub fn formula_seeds() -> Vec<FormulaSeed> {
    let mut seeds = arithmetic_seeds();
    seeds.extend(remaining_seeds());
    seeds
}

fn baseline_function(seed: &FormulaSeed) -> String {
    let needle = format!("fn {}(", seed.name);
    let replacement = "fn __formula_baseline(".to_owned();
    seed.source.replacen(&needle, &replacement, 1)
}

pub fn boundary_test_module(seed: &FormulaSeed) -> String {
    let baseline = baseline_function(seed);
    let points = BOUNDARY_POINTS
        .iter()
        .map(|value| value.to_string())
        .collect::<Vec<String>>()
        .join(", ");
    format!(
        "#[cfg(test)]\nmod __bpc_formula_equivalence {{\n    use super::*;\n{baseline}\n    #[test]\n    fn boundary_points_match() {{\n        let points: [i64; {}] = [{points}];\n        for &point in &points {{\n            assert_eq!({name}(point), __formula_baseline(point));\n        }}\n    }}\n}}\n",
        BOUNDARY_POINTS.len(),
        name = seed.name
    )
}
