use super::support::benchmark_root;
use bpc_neuro::repo_synth::{RepoConfig, run_repo_synth};
use bpc_neuro::verify_pool::CodeLanguage;
use std::fs;

const SIX_MODULE_PROMPT: &str = "\
module types: types_pack(a: i64, b: i64) -> i64: return a + b, types_wrap(v: i64) -> i64: return v & 255
module codec: codec_encode(v: i64) -> i64: return v ^ 165, codec_decode(v: i64) -> i64: return v ^ 165 depends on types
module ring: ring_step(state: i64, value: i64) -> i64: return state * 2 + value, ring_reset(state: i64) -> i64: return state & 0 depends on types
module router: router_pick(key: i64, value: i64) -> i64: return ring_step(key, value), router_mask(key: i64) -> i64: return key & 255 depends on ring
module engine: engine_step(state: i64, value: i64) -> i64: return router_pick(state, value) + 1, engine_mix(value: i64) -> i64: return codec_encode(value) depends on codec, router
module api: api_run(input: i64) -> i64: return engine_step(input, 7), api_decode(value: i64) -> i64: return codec_decode(value) depends on engine, codec";

const INTEGRATION_TEST: &str = r#"#[test]
fn chained_six_module_contract() {
    assert_eq!(repo_synth::types::types_pack(2, 3), 5);
    assert_eq!(repo_synth::types::types_wrap(-1), 255);
    assert_eq!(repo_synth::codec::codec_encode(5), 160);
    assert_eq!(repo_synth::codec::codec_decode(160), 5);
    assert_eq!(repo_synth::ring::ring_step(4, 7), 15);
    assert_eq!(repo_synth::router::router_pick(4, 7), 15);
    assert_eq!(repo_synth::engine::engine_step(4, 7), 16);
    assert_eq!(repo_synth::engine::engine_mix(5), 160);
    assert_eq!(repo_synth::api::api_run(5), 18);
    assert_eq!(repo_synth::api::api_decode(5), 160);
}
"#;

pub fn run() -> (bool, String) {
    let root = benchmark_root("repo-six");
    let tests = root.join("tests");
    if fs::create_dir_all(&tests).is_err() {
        return (false, "cannot create tests directory".to_owned());
    }
    if fs::write(tests.join("integration.rs"), INTEGRATION_TEST).is_err() {
        return (false, "cannot write integration test".to_owned());
    }
    let config = RepoConfig {
        language: CodeLanguage::Rust,
        batch: 64,
        iterations: 4,
        max_files: 16,
    };
    let result = run_repo_synth(&root, SIX_MODULE_PROMPT, &config);
    let _ = fs::remove_dir_all(&root);
    match result {
        Ok(report) => {
            let solved = report.modules == 6 && report.failed == 0 && report.passed == 6;
            if solved {
                eprintln!(
                    "v4-repo-six SOLVED modules={} passed={} contracts={}",
                    report.modules, report.passed, report.contracts
                );
                (true, "repo".to_owned())
            } else {
                let first = report
                    .files
                    .iter()
                    .find(|item| !item.success)
                    .map(|item| format!("{}: {}", item.module, item.diagnostics))
                    .unwrap_or_else(|| "unknown module failure".to_owned());
                eprintln!(
                    "v4-repo-six unsolved modules={} passed={} failed={} diagnostics={}",
                    report.modules,

                    report.passed,
                    report.failed,
                    first.chars().take(160).collect::<String>()
                );
                (false, String::new())
            }
        }
        Err(error) => {
            eprintln!("v4-repo-six agent error: {error}");
            (false, String::new())
        }
    }
}
