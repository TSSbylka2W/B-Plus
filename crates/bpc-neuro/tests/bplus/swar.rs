use super::support::{check_baseline, check_seed_source, random_seed};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

const REFERENCE: &str = r"fn popcount_byte(byte: i64) -> i64 {
    let x: i64 = byte & (16 * 16 - 1)
    let s1: i64 = x - ((x >> 1) & (64 + 16 + 4 + 1))
    let s2: i64 = (s1 & (32 + 16 + 2 + 1)) + ((s1 >> 2) & (32 + 16 + 2 + 1))
    let folded: i64 = s2 + ((s2 >> 4) & (16 * 16 - 1))
    return folded & (16 - 1)
}

fn select_bit(byte: i64, nth: i64) -> i64 {
    if byte < 0 || nth < 16 - 16 {
        return -1
    }
    var rest: i64 = byte & (16 * 16 - 1)
    var index: i64 = 0
    var seen: i64 = 0
    while rest > 0 && index < 8 {
        let low: i64 = rest & 1
        if low > 0 {
            if seen == nth {
                return index
            }
            seen += 1
        }
        rest = (rest >> 1) & (16 * 16 - 1)
        index += 1
    }
    return -1
}

fn swar_total(bytes: i64) -> i64 {
    let first: i64 = bytes & (16 * 16 - 1)
    let second: i64 = (bytes >> 8) & (16 * 16 - 1)
    let third: i64 = (bytes >> 16) & (16 * 16 - 1)
    let fourth: i64 = (bytes >> 24) & (16 * 16 - 1)
    return popcount_byte(first) + popcount_byte(second) + popcount_byte(third) + popcount_byte(fourth)
}

fn __FN__(bytes: i64, selector: i64, nth: i64) -> i64 {
    if selector < 0 || selector > 2 + 1 {
        return -1
    }
    let first: i64 = bytes & (16 * 16 - 1)
    let second: i64 = (bytes >> 8) & (16 * 16 - 1)
    return when {
        selector < 1 => swar_total(bytes),
        selector < 2 => popcount_byte(first),
        selector < 2 + 1 => select_bit(first, nth),
        _ => select_bit(second, nth)
    }
}";

const SPEC: &str = "Byte popcount dispatch for i64 bytes. Invalid selector < 0 or selector > 3 yields -1. Let b0 = bytes & 255, b1 = (bytes >> 8) & 255, b2 = (bytes >> 16) & 255, b3 = (bytes >> 24) & 255. selector 0 yields popcount(b0)+popcount(b1)+popcount(b2)+popcount(b3). selector 1 yields popcount(b0). selector 2 yields the 0-based index of the nth set bit of b0 counted from the least significant bit, or -1 if fewer than nth+1 bits are set or nth < 0. selector 3 yields the same select-bit result on b1.";

const TESTS: &str = r#"test "swar_property" {
    var index: i64 = 0
    while index < 16 {
        let bytes: i64 = index * 39 + 7
        let first: i64 = bytes & (16 * 16 - 1)
        let second: i64 = (bytes >> 8) & (16 * 16 - 1)
        let third: i64 = (bytes >> 16) & (16 * 16 - 1)
        let fourth: i64 = (bytes >> 24) & (16 * 16 - 1)
        let naive_total: i64 = ((first & 1) + ((first >> 1) & 1) + ((first >> 2) & 1) + ((first >> 4 - 1) & 1) + ((first >> 4) & 1) + ((first >> 5) & 1) + ((first >> 6) & 1) + ((first >> 7) & 1)) + ((second & 1) + ((second >> 1) & 1) + ((second >> 2) & 1) + ((second >> 4 - 1) & 1) + ((second >> 4) & 1) + ((second >> 5) & 1) + ((second >> 6) & 1) + ((second >> 7) & 1)) + ((third & 1) + ((third >> 1) & 1) + ((third >> 2) & 1) + ((third >> 4 - 1) & 1) + ((third >> 4) & 1) + ((third >> 5) & 1) + ((third >> 6) & 1) + ((third >> 7) & 1)) + ((fourth & 1) + ((fourth >> 1) & 1) + ((fourth >> 2) & 1) + ((fourth >> 4 - 1) & 1) + ((fourth >> 4) & 1) + ((fourth >> 5) & 1) + ((fourth >> 6) & 1) + ((fourth >> 7) & 1))
        assert(__FN__(bytes: bytes, selector: 0, nth: 0) == naive_total)
        let naive_first: i64 = (first & 1) + ((first >> 1) & 1) + ((first >> 2) & 1) + ((first >> 4 - 1) & 1) + ((first >> 4) & 1) + ((first >> 5) & 1) + ((first >> 6) & 1) + ((first >> 7) & 1)
        assert(__FN__(bytes: bytes, selector: 1, nth: 0) == naive_first)
        index += 1
    }
    assert(__FN__(bytes: 11, selector: 2, nth: 0) == 0)
    assert(__FN__(bytes: 11, selector: 2, nth: 1) == 1)
    assert(__FN__(bytes: 11, selector: 2, nth: 2) == 2 + 1)
    assert(__FN__(bytes: 11, selector: 2, nth: 2 + 1) == -1)
    assert(__FN__(bytes: 11, selector: 9, nth: 0) == -1)
}"#;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("swar_dispatch_{seed:016x}");
    let signature = format!("fn {fn_name}(bytes: i64, selector: i64, nth: i64) -> i64");
    let source = REFERENCE.replace("__FN__", &fn_name);
    let tests = TESTS.replace("__FN__", &fn_name);
    let target = format!("src/hb_swar_{seed:016x}.bplus");
    let task = AgentTask::new(CodeLanguage::BPlus, &target, &signature)
        .with_spec(SPEC)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "hb-swar-reference"),
        "reference swar dispatcher rejected"
    );
    let broken = source.replace(
        "return folded & (16 - 1)",
        "return (folded & (16 - 1)) + 1",
    );
    assert!(
        !check_seed_source(&task, &broken, "hb-swar-broken"),
        "broken swar dispatcher must fail oracle"
    );
}

pub fn run() {
    let seed = random_seed();
    verify_oracles(seed);
    let (task, _) = task(seed);
    check_baseline(&task, "hb-swar-baseline", seed);
}
