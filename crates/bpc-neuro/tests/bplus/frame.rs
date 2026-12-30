use super::support::{check_baseline, check_seed_source, random_seed};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

const REFERENCE: &str = r"fn __FN__(header: i64, payload: i64) -> i64 {
    let magic: i64 = header & 15
    if magic - 8 != 0 {
        return -1
    }
    let version: i64 = (header >> 4) & 15
    if version - 2 != 0 {
        return -1
    }
    let length: i64 = (header >> 8) & (16 * 16 * 16 * 16 - 1)
    if length > 16 * 16 {
        return -1
    }
    let flags: i64 = (header >> 24) & 15
    let low_part: i64 = payload & (16 * 16 * 16 * 16 - 1)
    let high_part: i64 = (payload >> 16) & (16 * 16 * 16 * 16 - 1)
    let checksum: i64 = (low_part + high_part + length + flags) & (16 * 16 - 1)
    return length * (16 * 16) + flags * 16 + (checksum & (16 - 1))
}";

const SPEC: &str = "Packed frame parser. Header fields: magic = header & 15 must equal 8; version = (header >> 4) & 15 must equal 2; length = (header >> 8) & 65535 must be <= 256; flags = (header >> 24) & 15. Payload words: low = payload & 65535; high = (payload >> 16) & 65535. Checksum nibble = ((low + high + length + flags) & 255) & 15. Invalid magic, version != 2, or length > 256 yields -1. Otherwise result is length * 256 + flags * 16 + checksum nibble.";

const TESTS: &str = r#"test "frame_parser_property" {
    var index: i64 = 0
    while index < 16 {
        let payload: i64 = index * 257 + 3
        let flags: i64 = index & 7
        let header: i64 = 8 + 2 * 16 + index * 256 + flags * 16 * 16 * 16 * 16 * 16 * 16
        let low_part: i64 = payload & (16 * 16 * 16 * 16 - 1)
        let high_part: i64 = (payload >> 16) & (16 * 16 * 16 * 16 - 1)
        let checksum: i64 = (low_part + high_part + index + flags) & (16 * 16 - 1)
        let expected: i64 = index * (16 * 16) + flags * 16 + (checksum & (16 - 1))
        let actual: i64 = __FN__(header, payload)
        assert(actual == expected)
        index += 1
    }
    let invalid_magic: i64 = 7 + 2 * 16 + 4 * 256
    let rejected: i64 = __FN__(invalid_magic, 9)
    assert(rejected == -1)
    let too_large: i64 = 8 + 2 * 16 + (16 * 16 + 1) * 256
    assert(__FN__(too_large, 9) == -1)
}"#;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("frame_parse_{seed:016x}");
    let signature = format!("fn {fn_name}(header: i64, payload: i64) -> i64");
    let source = REFERENCE.replace("__FN__", &fn_name);
    let tests = TESTS.replace("__FN__", &fn_name);
    let target = format!("src/hb_frame_{seed:016x}.bplus");
    let task = AgentTask::new(CodeLanguage::BPlus, &target, &signature)
        .with_spec(SPEC)
        .with_test(&tests)
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "hb-frame-reference"),
        "reference packed frame parser rejected"
    );
    let broken = source.replace(
        "let magic: i64 = header & 15",
        "let magic: i64 = header & (8 - 1)",
    );
    assert!(
        !check_seed_source(&task, &broken, "hb-frame-broken"),
        "broken packed frame parser must fail oracle"
    );
}

pub fn run() {
    let seed = random_seed();
    verify_oracles(seed);
    let (task, _) = task(seed);
    check_baseline(&task, "hb-frame-baseline", seed);
}
