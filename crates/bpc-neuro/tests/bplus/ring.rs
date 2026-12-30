use super::support::{check_baseline, check_seed_source, random_seed};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

const REFERENCE: &str = r"var RING_HEAD: i64 = 0
var RING_TAIL: i64 = 0
var RING_HASH: i64 = 0

fn __FN__(cap: Global, capacity: i64, op: i64, value: i64) -> i64 {
    if cap != cap {
        return -1
    }
    if capacity <= 0 {
        return -1
    }
    let used: i64 = RING_HEAD - RING_TAIL
    if op < 1 {
        if used >= capacity {
            return -1
        }
        RING_HASH = (RING_HASH * (32 + 1) + value) & (16 * 16 * 16 * 16 - 1)
        RING_HEAD += 1
        return RING_HEAD * 16 + used
    }
    if used <= 0 {
        return -1
    }
    RING_TAIL += 1
    return RING_HASH & (16 * 16 - 1)
}";

const SPEC: &str = "Ring buffer over global i64 state RING_HEAD, RING_TAIL, RING_HASH initially 0. Capacity <= 0 or cap != cap yields -1. used = RING_HEAD - RING_TAIL. Push when op < 1: if used >= capacity result is -1; else RING_HASH = (RING_HASH * 33 + value) & 4294967295, RING_HEAD = RING_HEAD + 1, result is RING_HEAD * 16 + used. Pop when op >= 1: if used <= 0 result is -1; else RING_TAIL = RING_TAIL + 1, result is RING_HASH & 255.";

const TESTS: &str = r#"test "ring_state_sequence" {
    let first: i64 = __FN__(cap: cap_global(), capacity: 4, op: 0, value: 10)
    assert(first == 16)
    let second: i64 = __FN__(cap: cap_global(), capacity: 4, op: 0, value: 20)
    assert(second == 33)
    let third: i64 = __FN__(cap: cap_global(), capacity: 4, op: 0, value: 30)
    assert(third == 50)
    let fourth: i64 = __FN__(cap: cap_global(), capacity: 4, op: 0, value: 40)
    assert(fourth == 67)
    let full: i64 = __FN__(cap: cap_global(), capacity: 4, op: 0, value: 50)
    assert(full == -1)
    let popped: i64 = __FN__(cap: cap_global(), capacity: 4, op: 1, value: 0)
    assert(popped == 228)
    let pushed: i64 = __FN__(cap: cap_global(), capacity: 4, op: 0, value: 60)
    assert(pushed == 83)
    let bad_capacity: i64 = __FN__(cap: cap_global(), capacity: 0, op: 0, value: 1)
    assert(bad_capacity == -1)
}"#;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("ring_state_{seed:016x}");
    let signature =
        format!("fn {fn_name}(cap: Global, capacity: i64, op: i64, value: i64) -> i64");
    let source = REFERENCE.replace("__FN__", &fn_name);
    let tests = TESTS.replace("__FN__", &fn_name);
    let target = format!("src/hb_ring_{seed:016x}.bplus");
    let task = AgentTask::new(CodeLanguage::BPlus, &target, &signature)
        .with_spec(SPEC)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "hb-ring-reference"),
        "reference ring state rejected"
    );
    let broken = source.replace(
        "RING_HASH * (32 + 1)",
        "RING_HASH * 32",
    );
    assert!(
        !check_seed_source(&task, &broken, "hb-ring-broken"),
        "broken ring state must fail oracle"
    );
}

pub fn run() {
    let seed = random_seed();
    verify_oracles(seed);
    let (task, _) = task(seed);
    check_baseline(&task, "hb-ring-baseline", seed);
}
