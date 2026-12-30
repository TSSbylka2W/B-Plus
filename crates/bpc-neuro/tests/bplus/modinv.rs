use super::support::{check_baseline, check_seed_source, random_seed};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

const REFERENCE: &str = r"fn mod_inverse(value: i64, modulus: i64) -> i64 {
    if modulus <= 1 {
        return -1
    }
    if value < 0 {
        return -1
    }
    var old_r: i64 = value % modulus
    var current_r: i64 = modulus
    var old_s: i64 = 1
    var current_s: i64 = 0
    var steps: i64 = 0
    while current_r > 0 && steps < 16 * 16 {
        if current_r <= 0 {
            return -1
        }
        let quotient: i64 = old_r / current_r
        let next_r: i64 = old_r - quotient * current_r
        old_r = current_r
        current_r = next_r
        let next_s: i64 = old_s - quotient * current_s
        old_s = current_s
        current_s = next_s
        steps += 1
    }
    if current_r > 0 {
        return -1
    }
    if old_r - 1 != 0 {
        return -1
    }
    let normalized: i64 = old_s % modulus
    if normalized < 0 {
        return normalized + modulus
    }
    return normalized
}

fn tiled_mul(first: i64, second: i64, modulus: i64) -> i64 {
    if modulus <= 1 || first < 0 || second < 0 {
        return -1
    }
    let block: i64 = (first / 16) * 16
    let low: i64 = first - block
    let high_part: i64 = (block % modulus) * (second % modulus)
    let low_part: i64 = (low % modulus) * (second % modulus)
    return (high_part + low_part) % modulus
}

fn __FN__(value: i64, divisor: i64, modulus: i64) -> i64 {
    if modulus <= 1 {
        return -1
    }
    let inverse: i64 = mod_inverse(value: divisor, modulus: modulus)
    if inverse < 0 {
        return -1
    }
    return tiled_mul(first: value, second: inverse, modulus: modulus)
}";

const SPEC: &str = "Modular product over i64. For modulus > 1 and divisor >= 0 with gcd(divisor, modulus) = 1, the modular inverse d is the unique residue in 0..modulus with (d * divisor) mod modulus = 1. Result is (value * d) mod modulus as canonical residue in 0..modulus. Result is -1 when modulus <= 1, divisor < 0, value < 0, or no inverse exists. Intermediate inverse uses bounded extended Euclid with modulus reductions and stays nonnegative.";

const TESTS: &str = r#"test "mod_property" {
    let inverse: i64 = __FN__(value: 1, divisor: 3, modulus: 11)
    assert(inverse == 4)
    let other: i64 = __FN__(value: 5, divisor: 7, modulus: 13)
    assert(other == 2 * 5 % 13)
    let missing: i64 = __FN__(value: 5, divisor: 6, modulus: 9)
    assert(missing == -1)
    var divisor: i64 = 2
    while divisor < 16 {
        let value: i64 = 11
        let result: i64 = __FN__(value: value, divisor: divisor, modulus: 13)
        if result >= 0 {
            assert((result * divisor) % 13 == value % 13)
        } else {
            assert(result == -1)
        }
        divisor += 1
    }
}"#;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("mod_solve_{seed:016x}");
    let signature = format!("fn {fn_name}(value: i64, divisor: i64, modulus: i64) -> i64");
    let source = REFERENCE.replace("__FN__", &fn_name);
    let tests = TESTS.replace("__FN__", &fn_name);
    let target = format!("src/hb_modinv_{seed:016x}.bplus");
    let task = AgentTask::new(CodeLanguage::BPlus, &target, &signature)
        .with_spec(SPEC)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "hb-modinv-reference"),
        "reference modular solver rejected"
    );
    let broken = source.replace(
        "return tiled_mul(first: value, second: inverse, modulus: modulus)",
        "return tiled_mul(first: value, second: inverse, modulus: modulus) + 1",
    );
    assert!(
        !check_seed_source(&task, &broken, "hb-modinv-broken"),
        "broken modular solver must fail oracle"
    );
}

pub fn run() {
    let seed = random_seed();
    verify_oracles(seed);
    let (task, _) = task(seed);
    check_baseline(&task, "hb-modinv-baseline", seed);
}
