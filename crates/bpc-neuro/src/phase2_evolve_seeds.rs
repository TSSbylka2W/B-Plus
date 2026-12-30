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

pub fn formula_seeds() -> Vec<FormulaSeed> {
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
    ]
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
