use super::observe_care;
use crate::live::LiveReport;
use crate::senses::{SensoryEvent, SensoryKind, unix_millis};
use crate::watchdog::ThermalSample;
use crate::workspace::GlobalWorkspace;
use std::fs;

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "bpc-live-care-{name}-{}-{}",
        std::process::id(),
        unix_millis()
    ));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    root
}

#[test]
fn live_care_surfaces_proactive_initiative_under_overload() {
    let root = temp_root("overload");
    let mut workspace = GlobalWorkspace::new();
    let mut cognitive = workspace.step(&root, "собери проект");
    cognitive.initiative = None;
    let mut report = LiveReport {
        last_goal: "repair_compiler_bottleneck".to_owned(),
        ..LiveReport::default()
    };
    let sample = ThermalSample {
        gpu_temp_c: Some(88.0),
        cpu_load_percent: 96.0,
        fullscreen_3d: false,
    };
    let events = vec![
        SensoryEvent::new(
            SensoryKind::CompilerError,
            "",
            "error[E0308]: mismatched types",
        ),
        SensoryEvent::new(SensoryKind::FileModified, "crates/demo.rs", "save"),
    ];
    observe_care(
        &mut workspace,
        &mut cognitive,
        &events,
        &sample,
        2,
        &mut report,
    );
    assert_eq!(report.proactive_care_actions, 1);
    assert_eq!(report.last_care_target, "compiler_bottleneck");
    assert!(
        cognitive
            .initiative
            .as_ref()
            .is_some_and(|item| item.kind == crate::agency::InitiativeKind::ProactiveCare)
    );
    let _ = fs::remove_dir_all(&root);
}
