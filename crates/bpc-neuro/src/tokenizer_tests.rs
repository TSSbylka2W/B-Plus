use super::{Tokenizer, VOCAB_SIZE};

#[test]
fn seeds_contain_specials_and_bplus_tokens() {
    let tokenizer = Tokenizer::seeded();
    assert_eq!(tokenizer.special_id("<pad>"), Some(0));
    assert_eq!(tokenizer.special_id("<err>"), Some(4));
    assert!(tokenizer.token_id("fn").is_some());
    assert!(tokenizer.token_id("when").is_some());
    assert!(tokenizer.token_id("u8x32").is_some());
    assert!(tokenizer.token_id("BitPlane<256>").is_some());
    assert!(tokenizer.token_id("E0521").is_some());
    assert!(tokenizer.token_id("E0584").is_some());
}

#[test]
fn encode_decode_roundtrip_and_vocab_size() {
    let sources = vec![
        "fn main() { let x: i64 = 1 return x }".to_owned(),
        "pure fn f(a: u8x32) -> u8x32 { return a }".to_owned(),
    ];
    let tokenizer = Tokenizer::train_from_sources(&sources);
    assert_eq!(tokenizer.len(), VOCAB_SIZE);
    let text = "fn main() { let x: i64 = 1 return x }";
    let ids = tokenizer.encode(text);
    assert_ne!(ids.len(), 0);
    assert_eq!(tokenizer.decode(&ids), text);
}

#[test]
fn vocab_roundtrips_through_bytes() {
    let tokenizer = Tokenizer::seeded();
    let path = std::env::temp_dir().join(format!("bpc-vocab-{}.bin", std::process::id()));
    tokenizer.save(&path).expect("save vocab");
    let loaded = Tokenizer::load(&path).expect("load vocab");
    assert_eq!(loaded.len(), tokenizer.len());
    assert_eq!(loaded.encode("fn main()"), tokenizer.encode("fn main()"));
    let _ = std::fs::remove_file(path);
}
