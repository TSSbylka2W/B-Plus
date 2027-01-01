use crate::ask_context::{is_code_intent, is_everyday_node, is_technical_node, is_technical_text};
use crate::intent::{IntentKind, predict_intent};
use crate::neuromod::NeuromodulatorState;
use bpc_vault::Node;

#[test]
fn technical_text_is_detected() {
    assert!(is_technical_text("исправь src/lib.rs в крейте"));
    assert!(is_technical_text("crates/bpc-neuro/src/sft_decoder.rs"));
    assert!(is_technical_text("C:\\B-Plus\\crates"));
    assert!(is_technical_text("context=anastasia_state"));
    assert!(is_technical_text("снимок состояния памяти"));
    assert!(is_technical_text("ошибка E0308 в строке 42"));
    assert!(!is_technical_text(
        "сегодня была гроза, и я долго читал книгу"
    ));
    assert!(!is_technical_text("мне спокойно и тепло на душе"));
}

#[test]
fn life_nodes_pass_everyday_filter() {
    let life = Node::new(
        "mem-life-1",
        7,
        "Life episode",
        &["memory", "life", "episodic", "read"],
        "time=1700 valence=0.20 energy=0.35 context=read book story=теплый вечер за чтением",
    );
    assert!(!is_technical_node(&life));
    assert!(is_everyday_node(&life));
    let code = Node::new(
        "mem-life-2",
        7,
        "Life episode",
        &["memory", "life", "episodic"],
        "time=1700 valence=0.10 energy=0.30 context=life story=правил crates/bpc-neuro/src/lib.rs",
    );
    assert!(is_technical_node(&code));
    assert!(!is_everyday_node(&code));
}

#[test]
fn everyday_intents_are_classified() {
    let neuro = NeuromodulatorState::new();
    let farewell = predict_intent("пока", &[], &neuro);
    assert_eq!(farewell.kind, IntentKind::Farewell);
    assert!(farewell.kind.is_everyday());
    let thanks = predict_intent("спасибо", &[], &neuro);
    assert_eq!(thanks.kind, IntentKind::Gratitude);
    assert!(thanks.kind.is_everyday());
    let personal = predict_intent("кто ты?", &[], &neuro);
    assert_eq!(personal.kind, IntentKind::Personal);
    assert!(personal.kind.is_everyday());
    let doing = predict_intent("что делаешь?", &[], &neuro);
    assert_eq!(doing.kind, IntentKind::Personal);
    let greeting = predict_intent("добрый день", &[], &neuro);
    assert_eq!(greeting.kind, IntentKind::Greeting);
}

#[test]
fn code_talk_is_separated_from_dialogue() {
    let neuro = NeuromodulatorState::new();
    let talk = predict_intent("спасибо, пока", &[], &neuro);
    assert!(!is_code_intent(&talk));
    let code = predict_intent(
        "исправь ошибку E0308 в crates/bpc-neuro/src/lib.rs и прогони тесты",
        &[],
        &neuro,
    );
    assert!(is_code_intent(&code));
    let angry = predict_intent("меня бесит этот баг, cargo падает", &[], &neuro);
    assert!(is_code_intent(&angry));
}
