use super::{MICROS, seed_once, tasks};
use bpc_neuro::code_tokenizer::CodeTokenizer;
use std::fs;

#[test]
fn stages_cover_curriculum_range() {
    let list = tasks(7);
    assert_eq!(list.len(), MICROS.len());
    assert!((15..=20).contains(&list.len()));
    let stages: Vec<u8> = MICROS.iter().map(|case| case.stage).collect();
    for stage in [1_u8, 2, 3, 4] {
        assert!(stages.contains(&stage));
    }
}

#[test]
fn seed_once_writes_reference_wins_with_tokens() {
    let dir = std::env::temp_dir().join(format!("bpc-curriculum-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let tokenizer = CodeTokenizer::seeded();
    seed_once(&dir, &tokenizer);
    seed_once(&dir, &tokenizer);
    let text = fs::read_to_string(dir.join("replay_wins.jsonl")).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), MICROS.len());
    for line in lines {
        assert!(line.contains("\"origin\":\"curriculum\""));
        assert!(line.contains("\"prompt_tokens\":["));
    }
    let _ = fs::remove_dir_all(&dir);
}
