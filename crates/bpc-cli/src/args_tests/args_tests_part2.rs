use super::*;

#[test]
fn parses_neuro_pretrain_and_read() {
    assert_eq!(
        parse(args(&[
            "neuro",
            "pretrain",
            "--corpus",
            "books",
            "--steps",
            "10",
            "--max-bytes",
            "5000",
            "--vocab",
            "64",
        ])),
        Ok(Command::NeuroPretrain {
            corpus: "books".to_owned(),
            max_bytes: 5000,
            steps: 10,
            vocab: 64,
        })
    );
    assert_eq!(
        parse(args(&[
            "neuro",
            "read",
            "book.txt",
            "--limit",
            "4",
            "--no-replay"
        ])),
        Ok(Command::NeuroRead {
            path: "book.txt".to_owned(),
            limit: 4,
            replay: false,
        })
    );
    assert!(parse(args(&["neuro", "pretrain"])).is_err());
    assert!(parse(args(&["neuro", "read"])).is_err());
}
