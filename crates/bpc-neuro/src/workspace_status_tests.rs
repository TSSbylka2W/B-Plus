use super::{is_status_query, render, status_result};
use std::fs;

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("bpc-status-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    root
}

#[test]
fn detects_greeting_and_status_queries_without_matching_code_requests() {
    assert!(is_status_query("привет"));
    assert!(is_status_query("Привет, Настя! Как ты?"));
    assert!(is_status_query("как дела?"));
    assert!(is_status_query("покажи статус системы"));
    assert!(is_status_query("hello, how are you"));
    assert!(!is_status_query(""));
    assert!(!is_status_query("напиши функцию merge intervals на Rust"));
    assert!(!is_status_query("create module alpha with add function"));
}

#[test]
fn renders_real_metrics_vault_and_goal_state() {
    let root = temp_root("render");
    fs::write(
        root.join(".bpc").join("neuro_metrics.txt"),
        "bplus=0.833\nrust=0.375\ntests=261\n",
    )
    .expect("write metrics");
    let text = render(&root);
    assert!(text.contains("Настя на связи"), "{text}");
    assert!(text.contains("7D Vault: nodes="), "{text}");
    assert!(text.contains("Golden Checkpoint:"), "{text}");
    assert!(text.contains("pass@1=0.833"), "{text}");
    assert!(text.contains("pass@1=0.375"), "{text}");
    assert!(text.contains("tests=261"), "{text}");
    assert!(text.contains("Goal:"), "{text}");
    let result = status_result(&root, "привет");
    assert!(result.is_ok());
    if let Ok(result) = result {
        assert_eq!(result.backend, "workspace-status");
        assert!(result.answer.contains("Metrics:"));
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn warm_affection_sft_examples_are_human_and_direct() {
    let examples = crate::sft_dataset::generate(crate::sft_dataset::DEFAULT_SFT_COUNT);
    let warm: Vec<_> = examples
        .iter()
        .filter(|example| example.social_note == "warm_affection")
        .collect();
    let unique: std::collections::HashSet<&str> =
        warm.iter().map(|example| example.user.as_str()).collect();
    assert_eq!(
        unique.len(),
        crate::sft_warm_affection::WARM_AFFECTION_SCENARIOS.len()
    );
    assert!(
        warm.iter()
            .all(|example| example.system.contains("impulse=direct_truth"))
    );
    assert!(warm.iter().all(|example| {
        !example.assistant.contains("nodes=") && !example.assistant.contains("pass@1")
    }));
    assert!(warm.iter().any(
        |example| example.assistant.contains("тепло") || example.assistant.contains("чувствую")
    ));
}
