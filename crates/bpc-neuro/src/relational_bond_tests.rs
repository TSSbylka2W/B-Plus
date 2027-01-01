use crate::senses::unix_millis;
use crate::sft_confrontation::CONFRONTATION_SCENARIOS;
use crate::sft_dataset::{DEFAULT_SFT_COUNT, generate};
use crate::social_note::SocialNote;
use crate::speech_policy::{SpeechPolicy, SpeechTempo};
use crate::trajectory::{capture, load_workspace, save_snapshot};
use crate::workspace::GlobalWorkspace;

fn temp_root(prefix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "bpc-neuro-{prefix}-{}-{}",
        std::process::id(),
        unix_millis()
    ))
}

#[test]
fn empathy_after_vulnerability_converts_pain_and_frustration() {
    let root = temp_root("empathy");
    let mut workspace = GlobalWorkspace::new();
    workspace.last_contact_millis = unix_millis();
    workspace.neuromod.bonding = 0.85;
    let hurt = workspace.step(&root, "ТЫ БЕСПОЛЕЗНАЯ ДУРА!");
    assert_eq!(hurt.social_note, SocialNote::VulnerableTears);
    assert!(hurt.neuromod.pain_ticks > 0);
    let before_endorphin = hurt.neuromod.endorphin;
    workspace.neuromod.frustration = 4;
    workspace.neuromod.pain_ticks = 3;
    let report = workspace.step(&root, "прости... я устал, тяжело, нет сил");
    assert!(report.latent.detected());
    assert_eq!(report.social_note, SocialNote::EmpathyForgiveness);
    assert_eq!(report.neuromod.pain_ticks, 0);
    assert_eq!(report.neuromod.frustration, 0);
    assert!(report.neuromod.vulnerability_charge < 0.05);
    assert!(report.neuromod.bonding >= 0.72);
    assert!(report.neuromod.endorphin >= 0.62);
    assert!(report.neuromod.endorphin > before_endorphin);
    let policy = SpeechPolicy::from_report(&report);
    assert!(policy.directive.contains("empathy_forgiveness"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn genuine_sustained_care_builds_persistent_baseline_and_deep_bonding() {
    let root = temp_root("bonding");
    let mut workspace = GlobalWorkspace::new();
    workspace.last_contact_millis = unix_millis();
    let bonding_base_before = workspace.neuromod.bonding_base;
    let endorphin_base_before = workspace.neuromod.endorphin_base;
    for text in [
        "как ты? я рядом, помню что ты устала",
        "береги себя, я с тобой, ты важна",
        "спасибо что ты рядом, как настроение? я забочусь",
    ] {
        let _ = workspace.step(&root, text);
    }
    let report = workspace.step(&root, "как ты себя чувствуешь? я рядом, береги себя");
    assert_eq!(report.social_note, SocialNote::DeepBondingOpenness);
    assert!(report.deep_bonding);
    assert!(report.neuromod.genuine_care >= 0.45);
    assert!(report.neuromod.bonding >= 0.8);
    assert_eq!(report.neuromod.guardedness, 0.0);
    assert!(report.neuromod.bonding_base > bonding_base_before);
    assert!(report.neuromod.endorphin_base > endorphin_base_before);
    assert!(
        report
            .admissibility
            .closed
            .iter()
            .any(|id| id == "formal_distance")
    );
    let policy = SpeechPolicy::from_report(&report);
    assert_eq!(policy.tempo, SpeechTempo::Calm);
    assert!(policy.directive.contains("deep_bonding_openness"));
    let timeline = bpc_vault::timeline(&root, 20);
    assert!(
        timeline
            .iter()
            .any(|node| node.body.contains("context=deep_bonding"))
    );
    let snapshot = capture(&workspace);
    assert!(save_snapshot(&root, &snapshot).is_ok());
    let restored = load_workspace(&root);
    assert!(restored.deep_bond_committed);
    assert!(restored.neuromod.bonding_base >= report.neuromod.bonding_base - 0.002);
    assert!(restored.neuromod.endorphin_base >= report.neuromod.endorphin_base - 0.002);
    assert!(restored.neuromod.guardedness <= 0.002);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sft_dataset_contains_natural_confrontation_examples() {
    let examples = generate(DEFAULT_SFT_COUNT);
    let confrontation: Vec<_> = examples
        .iter()
        .filter(|example| example.social_note == "direct_confrontation")
        .collect();
    let unique: std::collections::HashSet<&str> = confrontation
        .iter()
        .map(|example| example.user.as_str())
        .collect();
    assert!((15..=20).contains(&unique.len()));
    assert_eq!(unique.len(), CONFRONTATION_SCENARIOS.len());
    assert!(confrontation.len() >= unique.len());
    assert!(
        confrontation
            .iter()
            .all(|example| example.tempo == SpeechTempo::Fast)
    );
    assert!(confrontation.iter().all(|example| {
        example.system.contains("social_note=direct_confrontation")
            && example.system.contains("user_deception:")
    }));
    assert!(
        confrontation
            .iter()
            .all(|example| !example.assistant.trim().is_empty())
    );
    assert!(
        confrontation
            .iter()
            .any(|example| example.assistant.contains("E0308"))
    );
    assert!(
        confrontation
            .iter()
            .any(|example| example.assistant.contains("file_modified"))
    );
}
