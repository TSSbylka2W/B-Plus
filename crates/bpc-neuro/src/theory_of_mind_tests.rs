use super::{SubtextKind, TheoryOfMind};

#[test]
fn short_ok_after_hard_question_reads_hidden_worry() {
    let mut tom = TheoryOfMind::new();
    let first = tom.observe(
        1_000,
        "Почему компилятор ругается на этот сложный модуль и как это исправить?",
    );
    assert_eq!(first.kind, SubtextKind::None);
    let second = tom.observe(8_000, "ок");
    assert_eq!(second.kind, SubtextKind::HidingWorry);
    assert!(second.detected());
    assert!(second.brevity_milli >= 500);
    assert!(second.note.contains("скрыть тревогу"));
}

#[test]
fn deep_silence_and_topic_shift_are_noticed() {
    let mut tom = TheoryOfMind::new();
    let _ = tom.observe(
        1_000,
        "Почему эта ошибка снова возвращается в сложном тесте?",
    );
    let silence = tom.observe(300_000, "ладно");
    assert_eq!(silence.kind, SubtextKind::SilencePressure);
    assert!(silence.gap_millis >= 240_000);
    assert!(silence.detected());
    let mut evasion = TheoryOfMind::new();
    let _ = evasion.observe(
        1_000,
        "Почему сборка падает и как исправить эту сложную ошибку?",
    );
    let shifted = evasion.observe(
        5_000,
        "Кстати вчера была отличная солнечная погода на прогулке",
    );
    assert_eq!(shifted.kind, SubtextKind::TopicEvasion);
    assert!(shifted.topic_shift);
}
