use super::score_piece;
use crate::brain_model::{BrainModel, BrainShape};
use crate::code_tokenizer::CodeTokenizer;
use crate::decoder_guard::parse_contract;
use crate::neuro_agent_snn::{Beam, DecodeContext};
use crate::spiking_attention::{AttentionState, KV_DIM};
use crate::verify_pool_types::CodeLanguage;

fn penalty(signature: &str, text: &str, piece: &str) -> i64 {
    let Ok(shape) = BrainShape::new(8, 1) else {
        return 0;
    };
    let Ok(brain) = BrainModel::new(shape) else {
        return 0;
    };
    let tokenizer = CodeTokenizer::seeded();
    let contract = parse_contract(signature);
    let state = AttentionState::zero(1, KV_DIM);
    let prompt: Vec<u32> = tokenizer.encode("");
    let beam = Beam::new(prompt.clone(), text.to_owned(), &contract, state.row(0));
    let context = DecodeContext {
        brain: &brain,
        tokenizer: &tokenizer,
        state: &state,
        contract: &contract,
        language: CodeLanguage::Rust,
        prompt_text: text,
        prefix_tokens: &prompt,
        task_text: "",
        batch_index: 0,
        seed: 0,
        temperature_milli: 0,
        token_logits: None,
        prefix_logits: None,
    };
    score_piece(&context, &beam, piece)
}

#[test]
fn penalizes_void_return_expression() {
    assert_eq!(penalty("fn f() -> ()", "fn f() { return ", "0"), -600);
    assert_eq!(penalty("fn f() -> ()", "fn f() { return ", ";"), 0);
}

#[test]
fn penalizes_bare_option_and_slice_values() {
    let option = "fn f(buf: &mut [u32]) -> Option<i64>";
    assert_eq!(
        penalty(option, "fn f(buf: &mut [u32]) { return ", "0"),
        -600
    );
    assert_eq!(
        penalty(option, "fn f(buf: &mut [u32]) { return ", "Some"),
        0
    );
    assert_eq!(
        penalty(option, "fn f(buf: &mut [u32]) { return ", "buf"),
        -600
    );
    let int = "fn f(buf: &mut [u32]) -> i64";
    assert_eq!(penalty(int, "fn f(buf: &mut [u32]) { return ", "buf"), -600);
    assert_eq!(penalty(int, "fn f(buf: &mut [u32]) { return ", "1"), 0);
}

#[test]
fn penalizes_slice_and_string_arithmetic() {
    let slice = "fn f(buf: &mut [u32]) -> i64";
    assert_eq!(
        penalty(slice, "fn f(buf: &mut [u32]) { return buf ", "+"),
        -600
    );
    assert_eq!(
        penalty(slice, "fn f(buf: &mut [u32]) { return buf ", "["),
        0
    );
    let text = "fn f(left: &str, right: &str) -> i64";
    assert_eq!(
        penalty(text, "fn f(left: &str, right: &str) { return left ", "+"),
        -600
    );
    assert_eq!(
        penalty(text, "fn f(left: &str, right: &str) { return left ", "."),
        0
    );
}

#[test]
fn decode_batch_samples_distinct_seeded_hypotheses() {
    let tokenizer = CodeTokenizer::seeded();
    let Ok(shape) = BrainShape::new(tokenizer.len().max(8), 1) else {
        return;
    };
    let Ok(brain) = BrainModel::new(shape) else {
        return;
    };
    let signature = "pub fn scan(data: &[u8]) -> i64";
    let request = crate::neuro_agent_snn::DecodeRequest {
        language: CodeLanguage::Rust,
        signature,
        task: "count non zero bytes and return the sum",
        feedback: "",
        vault_context: "",
    };
    let (_, first) = crate::neuro_agent_snn::decode_batch(None, &brain, &tokenizer, &request, 8, 7);
    let (_, second) =
        crate::neuro_agent_snn::decode_batch(None, &brain, &tokenizer, &request, 8, 7);
    let (_, other) =
        crate::neuro_agent_snn::decode_batch(None, &brain, &tokenizer, &request, 8, 13);
    assert_eq!(first, second);
    let unique = |items: &[String]| {
        let mut values: Vec<&str> = items.iter().map(String::as_str).collect();
        values.sort_unstable();
        values.dedup();
        values.len()
    };
    assert!(unique(&first) > 1, "all decoded hypotheses were identical");
    assert_ne!(first, other, "salt did not change sampled hypotheses");
}
