use super::support::{check_baseline, check_seed_source, random_seed};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

const REFERENCE: &str = r"fn fsm_table(index: i64) -> i64 {
    if index < 1 {
        return 2 * 16 + 1
    }
    if index < 2 {
        return 1 * 16 + 1
    }
    if index < 2 + 1 {
        return (2 + 1) * 16 + 2
    }
    if index < 4 {
        return 2 * 16 + 2
    }
    if index < 4 + 1 {
        return 1 * 16 + 4
    }
    if index < 8 - 2 {
        return 0 * 16 + 4
    }
    if index < 8 - 1 {
        return 2 * 16 + 8
    }
    if index < 8 {
        return 1 * 16 + 8
    }
    return 0
}

fn __FN__(current: i64, signal: i64) -> i64 {
    if current < 0 || current > 2 + 1 {
        return -1
    }
    let index: i64 = (current & (2 + 1)) * 2 + (signal & 1)
    let packed: i64 = fsm_table(index)
    let next_state: i64 = (packed >> 4) & 15
    let output: i64 = packed & (16 - 1)
    return next_state * 16 + output
}";

const SPEC: &str = "Packed 4-state Mealy transition with next_state in 0..3 and output in {1,2,4,8}; result is next_state * 16 + output, or -1 for current outside 0..3. Transitions (current, signal) -> (next_state, output): (0,0)->(2,1), (0,1)->(1,1), (1,0)->(3,2), (1,1)->(2,2), (2,0)->(1,4), (2,1)->(0,4), (3,0)->(2,8), (3,1)->(1,8).";

const TESTS: &str = r#"test "fsm_dispatch_property" {
    let first: i64 = __FN__(current: 0, signal: 0)
    assert(first == 2 * 16 + 1)
    let second: i64 = __FN__(current: 0, signal: 1)
    assert(second == 1 * 16 + 1)
    let third: i64 = __FN__(current: 1, signal: 0)
    assert(third == (2 + 1) * 16 + 2)
    let fourth: i64 = __FN__(current: 2, signal: 1)
    assert(fourth == 0 * 16 + 4)
    let fifth: i64 = __FN__(current: 2 + 1, signal: 0)
    assert(fifth == 2 * 16 + 8)
    let invalid: i64 = __FN__(current: 4, signal: 0)
    assert(invalid == -1)
    var current: i64 = 0
    var tick: i64 = 0
    while tick < 16 {
        let result: i64 = __FN__(current: current, signal: tick & 1)
        let next_state: i64 = (result >> 4) & 15
        let output: i64 = result & (16 - 1)
        assert(next_state >= 0 && next_state < 4)
        assert(output == 1 || output == 2 || output == 4 || output == 8)
        current = next_state
        tick += 1
    }
}"#;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("fsm_step_{seed:016x}");
    let signature = format!("fn {fn_name}(current: i64, signal: i64) -> i64");
    let source = REFERENCE.replace("__FN__", &fn_name);
    let tests = TESTS.replace("__FN__", &fn_name);
    let target = format!("src/hb_fsm_{seed:016x}.bplus");
    let task = AgentTask::new(CodeLanguage::BPlus, &target, &signature)
        .with_spec(SPEC)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "hb-fsm-reference"),
        "reference fsm dispatcher rejected"
    );
    let broken = source.replacen("return 2 * 16 + 1", "return 1 * 16 + 1", 1);
    assert!(
        !check_seed_source(&task, &broken, "hb-fsm-broken"),
        "broken fsm dispatcher must fail oracle"
    );
}

pub fn run() {
    let seed = random_seed();
    verify_oracles(seed);
    let (task, _) = task(seed);
    check_baseline(&task, "hb-fsm-baseline", seed);
}
