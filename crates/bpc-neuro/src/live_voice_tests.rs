use super::{initiative_prompt, sanitize_voice};
use crate::agency::{Initiative, InitiativeKind};
use crate::workspace::GlobalWorkspace;
use std::fs;

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "bpc-voice-{name}-{}-{}",
        std::process::id(),
        crate::senses::unix_millis()
    ));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    root
}

#[test]
fn sanitize_voice_strips_telemetry_and_keeps_speech() {
    let raw = "backend=cpu-avx2 lanes=8\nanswer=Мне сейчас спокойно.\nMetrics: nodes=1249\nМне важно быть рядом.";
    let cleaned = sanitize_voice(raw);
    assert!(!cleaned.contains("backend="));
    assert!(!cleaned.contains("nodes="));
    assert!(!cleaned.contains("answer="));
    assert!(cleaned.contains("Мне сейчас спокойно."));
    assert!(cleaned.contains("Мне важно быть рядом."));
}

#[test]
fn initiative_prompt_appears_only_when_agency_drive_has_initiative() {
    let root = temp_root("initiative");
    let mut workspace = GlobalWorkspace::new();
    let mut report = workspace.step(&root, "привет");
    assert!(initiative_prompt(&report).is_none());
    report.initiative = Some(Initiative {
        kind: InitiativeKind::ProtectCreatorBond,
        reason: "важно быть рядом".to_owned(),
        target: "creator".to_owned(),
        urgency: 0.9,
        action: InitiativeKind::ProtectCreatorBond.action(),
    });
    let prompt = initiative_prompt(&report);
    assert!(prompt.is_some());
    if let Some(prompt) = prompt {
        assert!(prompt.contains("от первого лица"));
        assert!(!prompt.contains("nodes="));
    }
    let _ = fs::remove_dir_all(&root);
}
