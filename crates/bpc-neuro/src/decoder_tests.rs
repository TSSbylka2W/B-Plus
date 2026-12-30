use super::TransitionMask;
use crate::decoder::SpikeDecoder;
use crate::snn_core::SnnCore;
use crate::tokenizer::Tokenizer;

fn test_vault() -> bpc_vault::Vault {
    let mut vault = bpc_vault::builtin_vault();
    let body = "VECTORS ALLOW: float vectors `+ - * / == !=`; integer vectors `+ - & | ^ ~ == !=`; `%` on float vectors denied E0302";
    let _ = vault.insert(bpc_vault::Node::new(
        "rules-ops-matrix",
        3,
        "Operator allow/deny matrix",
        &["operators", "matrix", "e0302"],
        body,
    ));
    vault
}

#[test]
fn mask_forbids_invalid_operator_sequences_from_vault() {
    let tokenizer = Tokenizer::seeded();
    let vault = test_vault();
    let mask = TransitionMask::from_vault(&vault, &tokenizer);
    assert!(mask.vault_rules > 0);
    assert!(mask.forbidden_pairs > 0);
    let int_vec = tokenizer.token_id("u8x32").unwrap_or(0);
    let float_vec = tokenizer.token_id("f32x8").unwrap_or(0);
    let plus = tokenizer.token_id("+").unwrap_or(0);
    let percent = tokenizer.token_id("%").unwrap_or(0);
    let bit_and = tokenizer.token_id("&").unwrap_or(0);
    let pad = tokenizer.token_id("<pad>").unwrap_or(0);
    let fn_id = tokenizer.token_id("fn").unwrap_or(0);
    assert!(mask.is_allowed(int_vec, plus));
    assert!(!mask.is_allowed(int_vec, percent));
    assert!(!mask.is_allowed(float_vec, percent));
    assert!(!mask.is_allowed(float_vec, bit_and));
    assert!(!mask.is_allowed(fn_id, plus));
    assert!(!mask.is_allowed(fn_id, pad));
}

#[test]
fn decoder_generates_only_allowed_transitions() {
    let tokenizer = Tokenizer::seeded();
    let vault = test_vault();
    let mask = TransitionMask::from_vault(&vault, &tokenizer);
    let mut core = SnnCore::with_sizes(&[1792, 2048]);
    let prompt = vec![1_u32, tokenizer.token_id("fn").unwrap_or(0)];
    let mut decoder = SpikeDecoder::new(&mut core, &tokenizer, &mask);
    let generated = decoder.decode(&prompt, 3);
    assert!(generated.tokens.len() <= 3);
    let mut previous = prompt.last().copied();
    for token in &generated.tokens {
        if let Some(from) = previous {
            assert!(mask.is_allowed(from, *token));
        }
        previous = Some(*token);
    }
}
