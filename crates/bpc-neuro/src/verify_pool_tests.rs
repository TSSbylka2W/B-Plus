use super::{
    CodeLanguage, REWARD_STYLE_MILLI, REWARD_SUCCESS_MILLI, REWARD_SYNTAX_MILLI, VerifyRequest,
    best_index, cargo_check_calls, dense_reward_vectors, verify_batch, verify_one, worst_ranked,
};
use std::fmt::Write as _;

fn broken_line_fifteen() -> String {
    let mut source = String::from("fn broken(value_0: i64) -> i64 {\n");
    for line in 0..13 {
        let _ = writeln!(source, "    const c_{line}: i64 = {}", line + 1);
    }
    source.push_str("    return value_0 + \n}\n");
    source
}

fn request(language: CodeLanguage, source: &str) -> VerifyRequest {
    VerifyRequest::new(language, "candidate.bplus", source)
}

#[test]
fn valid_bplus_receives_full_reward() {
    let source = "fn add(left: i64, right: i64) -> i64 { return left + right }\n";
    let reward = verify_one(&request(CodeLanguage::BPlus, source));
    assert_eq!(
        reward.value_milli, REWARD_SUCCESS_MILLI,
        "{:?}",
        reward.diagnostics
    );
    assert!(reward.passed);
    assert_eq!(reward.diagnostics.len(), 0);
}

#[test]
fn syntax_error_receives_syntax_penalty_with_span() {
    let reward = verify_one(&request(CodeLanguage::BPlus, "fn broken( {"));
    assert!(!reward.passed);
    assert_eq!(reward.value_milli, REWARD_SYNTAX_MILLI);
    assert_eq!(reward.syntax_errors, 1);
    assert!(reward.diagnostics[0].start <= reward.diagnostics[0].end);
}

#[test]
fn rust_candidates_check_syntax_and_pool_batches() {
    let good = request(
        CodeLanguage::Rust,
        "pub fn add(a: i64, b: i64) -> i64 { a + b }\n",
    );
    let bad = request(CodeLanguage::Rust, "pub fn add(a: i64 { a }\n");
    assert!(verify_one(&good).passed);
    let bad_reward = verify_one(&bad);
    assert!(!bad_reward.passed);
    assert_eq!(bad_reward.value_milli, REWARD_SYNTAX_MILLI);
    let batch = vec![bad.clone(), good.clone(), bad, good];
    let rewards = verify_batch(&batch, 4);
    assert_eq!(rewards.len(), 4);
    assert!(rewards[1].passed);
    assert!(rewards[3].passed);
    let best = best_index(&rewards);
    assert!(best == Some(1) || best == Some(3));
    assert_eq!(worst_ranked(&rewards, 2).len(), 2);
}

#[test]
fn broken_line_fifteen_receives_dense_partial_reward() {
    let source = broken_line_fifteen();
    let reward = verify_one(&request(CodeLanguage::BPlus, &source));
    assert!(!reward.passed);
    assert!(reward.prefix_milli > 0);
    assert!(reward.structure_milli > 0);
    assert!(reward.value_milli > REWARD_SYNTAX_MILLI, "{reward:?}");
    let tokenizer = crate::code_tokenizer::CodeTokenizer::seeded();
    let (tokens, token_rewards) = dense_reward_vectors(&tokenizer, &source, &reward);
    assert_eq!(tokens.len(), token_rewards.len());
    assert!(token_rewards.iter().any(|value| *value > 0));
    assert!(token_rewards.iter().any(|value| *value < 0));
}

#[test]
fn verify_batch_does_not_spawn_disk_verification() {
    let before = cargo_check_calls();
    let source = "pub fn add(a: i64, b: i64) -> i64 { a + b }\n";
    let mut requests = Vec::new();
    for _ in 0..16 {
        let mut item = request(CodeLanguage::Rust, source);
        item.cargo_check = true;
        requests.push(item);
    }
    let rewards = verify_batch(&requests, 4);
    assert!(rewards.iter().all(|reward| reward.passed));
    assert_eq!(cargo_check_calls(), before);
}

#[test]
fn span_penalties_attach_to_tokens() {
    let item = super::diagnostic_item("E0546", "style", 4, 8, false);
    let reward = super::Reward::from_diagnostics(vec![item]);
    assert_eq!(reward.value_milli, REWARD_STYLE_MILLI);
    let penalties = reward.span_penalties(12);
    assert_eq!(penalties[3], 0);
    assert_eq!(penalties[4], REWARD_STYLE_MILLI);
    assert_eq!(penalties[7], REWARD_STYLE_MILLI);
    assert_eq!(penalties[8], 0);
}
