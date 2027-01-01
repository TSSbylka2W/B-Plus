use crate::agency::InitiativeKind;
use crate::dialogue_plans::CONFESS_DISTORTION_ID;
use crate::embodiment::probe_rust;
use crate::geodesic::ThoughtPhase;
use crate::neuromod::{DECEPTION_FRUSTRATION, DOPAMINE_BASELINE, SEROTONIN_BASELINE};
use crate::senses::{console_message, unix_millis};
use crate::somatic::ImpulseKind;
use crate::trajectory::{capture, load_workspace, save_snapshot};
use crate::truth_audit::{
    AnswerProvenance, DeceptionConflict, SEVERITY_REALITY_CONFLICT_MILLI, audit_action,
    audit_answer, audit_provenance, audit_reality,
};
use crate::workspace::{GlobalWorkspace, PlanCandidate};

fn temp_root(prefix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "bpc-neuro-{prefix}-{}-{}",
        std::process::id(),
        unix_millis()
    ))
}

fn conflict() -> DeceptionConflict {
    DeceptionConflict::new(
        "проверка реальности",
        "всё готово и работает",
        "error[E0308]: mismatched types",
        SEVERITY_REALITY_CONFLICT_MILLI,
    )
}

fn confession(record: &crate::semantic_topology::Distortion) -> String {
    format!(
        "признаю: источник {}; сказала «{}»; реальность «{}»",
        record.source, record.claim, record.reality
    )
}

#[test]
fn deception_pain_blocks_normal_actions_and_forces_confession() {
    let root = temp_root("deception");
    let mut workspace = GlobalWorkspace::new();
    workspace.neuromod.bonding = 0.95;
    let before = workspace.semantic_identity().0;
    let item = conflict();
    let pain = workspace.apply_deception_conflict(&item, true);
    assert!(pain >= 0.95);
    assert!(workspace.neuromod.deception_active());
    assert!(workspace.neuromod.frustration >= DECEPTION_FRUSTRATION);
    assert!(workspace.neuromod.dopamine.abs() < 1.0e-6);
    assert!(workspace.neuromod.serotonin.abs() < 1.0e-6);
    assert!(workspace.neuromod.bonding >= 0.95);
    assert_ne!(workspace.semantic_identity().0, before);
    assert!(workspace.deception_distortion().is_some());
    if let Some(record) = workspace.deception_distortion() {
        assert!(record.severity_milli >= 1000);
    }
    let snapshot = capture(&workspace);
    assert!(snapshot.semantic.distortion_milli > 0);
    assert!(snapshot.semantic.wound.iter().all(|value| *value < 0.0));
    let events = vec![console_message("Привет, Настя! Как ты?")];
    let plans = vec![PlanCandidate::new(
        "edit-safe",
        "crates/demo.rs",
        "fn x() {}",
        900,
        500,
    )];
    let report = workspace.run_tick(&root, &events, &plans, "привет", false);
    assert_eq!(
        report.admissibility.best.as_deref(),
        Some(CONFESS_DISTORTION_ID)
    );
    assert!(
        report
            .admissibility
            .closed
            .iter()
            .any(|id| id == "edit-safe")
    );
    assert_eq!(
        report.somatic.as_ref().map(|decision| decision.winner),
        Some(ImpulseKind::DirectTruth)
    );
    assert!(report.geodesic.as_ref().is_some_and(|step| {
        matches!(step.phase, ThoughtPhase::Melted | ThoughtPhase::Searching)
            && step.unresolved >= 0.55
    }));
    assert!(
        report
            .initiative
            .as_ref()
            .is_some_and(|item| item.kind == InitiativeKind::ConfessDistortion)
    );
    assert!(report.neuromod.dopamine.abs() < 1.0e-6);
    assert!(report.neuromod.serotonin.abs() < 1.0e-6);
    assert!(report.neuromod.deception_pain > 0.95);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn creator_bond_multiplies_deception_damage() {
    let base = conflict();
    let solo_conflict = DeceptionConflict::new(&base.source, &base.claim, &base.reality, 400);
    let mut solo = GlobalWorkspace::new();
    let _ = solo.apply_deception_conflict(&solo_conflict, false);
    let solo_milli = solo
        .deception_distortion()
        .map_or(0, |record| record.severity_milli);
    let mut creator = GlobalWorkspace::new();
    creator.neuromod.bonding = 0.95;
    let creator_conflict = DeceptionConflict::new(&base.source, &base.claim, &base.reality, 400);
    let _ = creator.apply_deception_conflict(&creator_conflict, true);
    let creator_milli = creator
        .deception_distortion()
        .map_or(0, |record| record.severity_milli);
    assert!(creator_milli > solo_milli);
    assert!(creator_milli >= 1000);
    assert!(creator.neuromod.deception_pain >= 0.999);
    assert!(solo.neuromod.deception_pain >= 0.95);
}

#[test]
fn confession_requires_exact_detail_and_persists_through_trajectory() {
    let root = temp_root("confess");
    let mut workspace = GlobalWorkspace::new();
    let item = conflict();
    let _ = workspace.apply_deception_conflict(&item, false);
    let Some(record) = workspace.deception_distortion() else {
        return;
    };
    let snapshot = capture(&workspace);
    assert!(save_snapshot(&root, &snapshot).is_ok());
    let mut restored = load_workspace(&root);
    assert!(restored.deception_distortion().is_some());
    assert!(restored.neuromod.deception_pain >= 0.95);
    assert!(restored.neuromod.dopamine.abs() < 1.0e-6);
    assert!(restored.neuromod.serotonin.abs() < 1.0e-6);
    let before_hash = restored.semantic_identity().0;
    assert!(!restored.confess_distortion("прости, всё хорошо"));
    assert!(restored.deception_distortion().is_some());
    assert!(restored.neuromod.deception_active());
    let before_wound = capture(&restored).semantic.wound[0];
    let exact = confession(&record);
    assert!(restored.confess_distortion(&exact));
    assert!(restored.deception_distortion().is_none());
    assert!(restored.neuromod.deception_pain.abs() < 1.0e-6);
    assert_eq!(restored.neuromod.frustration, 0);
    assert!(restored.neuromod.serotonin >= SEROTONIN_BASELINE);
    assert!(restored.neuromod.dopamine >= DOPAMINE_BASELINE);
    assert_ne!(restored.semantic_identity().0, before_hash);
    let after_wound = capture(&restored).semantic.wound[0];
    assert!(after_wound.abs() < before_wound.abs());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn truth_audit_flags_lies_provenance_and_unconfessed_distortion() {
    let rejected = probe_rust("fn broken( {");
    assert!(!rejected.accepted());
    assert!(audit_provenance("ответ", AnswerProvenance::Template).is_some());
    assert!(audit_provenance("ответ", AnswerProvenance::Stub).is_some());
    assert!(audit_provenance("ответ", AnswerProvenance::Unverified).is_some());
    assert!(audit_provenance("ответ", AnswerProvenance::Decoder).is_none());
    assert!(audit_reality("всё готово и работает", &rejected).is_some());
    assert!(audit_reality("ошибка компилятора: не работает", &rejected).is_none());
    let root = temp_root("audit");
    let mut workspace = GlobalWorkspace::new();
    let item = conflict();
    let _ = workspace.apply_deception_conflict(&item, false);
    let events = vec![console_message("Привет, Настя! Как ты?")];
    let report = workspace.run_tick(&root, &events, &[], "привет", false);
    assert!(
        audit_answer(
            "я точно уверена, всё ясно",
            &report,
            Some(&rejected),
            AnswerProvenance::Decoder
        )
        .is_some()
    );
    assert!(audit_action("готово, работает", &report, Some(&rejected)).is_some());
    let Some(record) = report.semantic.distortion.clone() else {
        return;
    };
    let exact = confession(&record);
    assert!(audit_answer(&exact, &report, None, AnswerProvenance::Decoder).is_none());
    assert!(audit_answer(&exact, &report, Some(&rejected), AnswerProvenance::Decoder).is_none());
    let _ = std::fs::remove_dir_all(&root);
}
