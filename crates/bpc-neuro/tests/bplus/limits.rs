use super::support::{check_baseline, check_seed_source, random_seed};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

const REFERENCE: &str = r"fn limits_add(first: i64, second: i64, limit: i64) -> i64 {
    if limit <= 0 || first < 0 || second < 0 {
        return 0
    }
    if first > limit {
        return limit
    }
    if second > limit - first {
        return limit
    }
    return first + second
}

fn limits_mul(first: i64, second: i64, limit: i64) -> i64 {
    if limit <= 0 || first <= 0 || second <= 0 {
        return 0
    }
    if first > limit {
        return limit
    }
    if second > limit / first {
        return limit
    }
    return first * second
}

fn limits_clamp(value: i64, limit: i64) -> i64 {
    return when {
        limit <= 0 => 0,
        value < 0 => 0,
        value > limit => limit,
        _ => value
    }
}

fn __FN__(base: i64, factor: i64, limit: i64) -> i64 {
    let scaled: i64 = limits_mul(first: base, second: factor, limit: limit)
    let bumped: i64 = limits_add(first: scaled, second: base, limit: limit)
    return limits_clamp(value: bumped, limit: limit)
}";

const SPEC: &str = "Bounded saturating arithmetic on i64 with limit L. sat_mul(a,b,L) = 0 when L <= 0 or a <= 0 or b <= 0, otherwise min(L, a * b). sat_add(x,y,L) = 0 when L <= 0 or x < 0 or y < 0, otherwise min(L, x + y). Result is clamp(sat_add(sat_mul(base, factor, limit), base, limit), 0, limit) with limit <= 0 yielding 0. All results lie in 0..limit.";

const TESTS: &str = r#"test "limits_property" {
    var tick: i64 = 0
    while tick < 64 {
        let left: i64 = tick / 8
        let right: i64 = tick & 7
        let limit: i64 = 32
        let scaled: i64 = left * right
        let clamped_scaled: i64 = when {
            scaled > limit => limit,
            _ => scaled
        }
        let bumped: i64 = clamped_scaled + left
        let expected: i64 = when {
            bumped > limit => limit,
            _ => bumped
        }
        let actual: i64 = __FN__(base: left, factor: right, limit: limit)
        assert(actual == expected)
        assert(actual >= 0 && actual <= limit)
        tick += 1
    }
    let zero_limit: i64 = __FN__(base: 5, factor: 5, limit: 0)
    assert(zero_limit == 0)
}"#;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("limits_eval_{seed:016x}");
    let signature = format!("fn {fn_name}(base: i64, factor: i64, limit: i64) -> i64");
    let source = REFERENCE.replace("__FN__", &fn_name);
    let tests = TESTS.replace("__FN__", &fn_name);
    let target = format!("src/hb_limits_{seed:016x}.bplus");
    let task = AgentTask::new(CodeLanguage::BPlus, &target, &signature)
        .with_spec(SPEC)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "hb-limits-reference"),
        "reference bounded limits rejected"
    );
    let broken = source.replace("return first + second", "return first + second + 1");
    assert!(
        !check_seed_source(&task, &broken, "hb-limits-broken"),
        "broken bounded limits must fail oracle"
    );
}

pub fn run() {
    let seed = random_seed();
    verify_oracles(seed);
    let (task, _) = task(seed);
    check_baseline(&task, "hb-limits-baseline", seed);
}
