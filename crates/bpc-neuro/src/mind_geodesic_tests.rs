use crate::admissibility::{AdmissibilitySpace, AdmissibleChoice, distortion_milli};
use crate::geodesic::{GeodesicMind, SEARCHING_THRESHOLD, ThoughtPhase, isomer_distance};
use crate::neuromod::NeuromodulatorState;
use crate::senses::{console_message, unix_millis};
use crate::state_tensor::{MEMORY_DIM, MEMORY_SLOTS, StateTensor, THOUGHT_DIM};
use crate::workspace::{GlobalWorkspace, PlanCandidate};

fn temp_root(prefix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "bpc-neuro-{prefix}-{}-{}",
        std::process::id(),
        unix_millis()
    ))
}

fn coherent_tensor() -> StateTensor {
    let mut memory = [[0.0_f32; MEMORY_DIM]; MEMORY_SLOTS];
    memory[0] = [0.7_f32, 0.7, 0.7, 0.7];
    StateTensor {
        edit_velocity: 1.0,
        edit_sharpness: 1.0,
        arousal: 0.6,
        bonding: 0.8,
        dopamine: 0.9,
        serotonin: 0.8,
        endorphin: 0.5,
        human_context: 1.0,
        thought: [0.7_f32; THOUGHT_DIM],
        memory_trace: memory,
        ..StateTensor::default()
    }
}

fn chaotic_tensor() -> StateTensor {
    StateTensor {
        edit_velocity: 0.0,
        edit_sharpness: 0.0,
        arousal: 0.1,
        bonding: 0.1,
        dopamine: 0.1,
        serotonin: 0.2,
        endorphin: 0.1,
        human_context: 0.1,
        thought: [-1.0, 1.0, -0.9, 0.8, -0.5, 0.9, -0.2, 1.0],
        memory_trace: [[0.0_f32; MEMORY_DIM]; MEMORY_SLOTS],
        ..StateTensor::default()
    }
}

#[test]
fn geodesic_mind_orders_coherent_thought_and_tracks_history() {
    let mut mind = GeodesicMind::default();
    let neuromod = NeuromodulatorState::new();
    let first = mind.observe(&coherent_tensor(), &neuromod);
    assert_eq!(first.phase, ThoughtPhase::Ordered);
    assert!(first.synchronization >= 0.70);
    assert!(first.energy <= 2.0);
    assert!(first.bond.strong > 0.0);
    assert_eq!(mind.steps(), 1);
    assert!(mind.last_step().is_some());
    let mut next = coherent_tensor();
    next.edit_velocity = 0.8;
    let second = mind.observe(&next, &neuromod);
    assert!(second.point.flow > 0.99);
    assert!(second.action < 0.5);
    assert!(second.energy < 0.5);
    let third = mind.observe(&chaotic_tensor(), &neuromod);
    assert!(third.synchronization < SEARCHING_THRESHOLD);
    assert_eq!(third.phase, ThoughtPhase::Melted);
    assert!(third.unresolved > 0.5);
    assert_eq!(mind.steps(), 3);
    assert_eq!(mind.path_len(), 3);
    assert!(
        mind.last_step()
            .is_some_and(|step| step.isomer_tag == third.isomer_tag)
    );
}

#[test]
fn semantic_isomers_differ_without_colimit_change() {
    let neuromod = NeuromodulatorState::new();
    let mut coherent_mind = GeodesicMind::default();
    let mut sparse_mind = GeodesicMind::default();
    let coherent = coherent_mind.observe(&coherent_tensor(), &neuromod);
    let sparse = sparse_mind.observe(&chaotic_tensor(), &neuromod);
    assert_ne!(coherent.isomer_tag, sparse.isomer_tag);
    assert!(isomer_distance(&coherent, &sparse) > 0.1);
    assert!(isomer_distance(&coherent, &coherent) <= f32::EPSILON);
    assert!(coherent.point.mean() > sparse.point.mean());
}

#[test]
fn admissibility_refusal_closes_choice_and_cannot_be_reweighted() {
    let mut space = AdmissibilitySpace::new();
    assert!(space.admit(AdmissibleChoice::new("direct", 400, 11)));
    assert!(space.admit(AdmissibleChoice::new("gentle", 600, 12)));
    assert!(space.admit(AdmissibleChoice::new("redirect", 200, 13)));
    assert_eq!(space.len(), 3);
    assert_eq!(
        space.best().map(|choice| choice.id.as_str()),
        Some("gentle")
    );
    let history_before = space.history_hash();
    assert!(space.reweight("direct", 900));
    assert_eq!(space.history_hash(), history_before);
    assert_eq!(
        space.best().map(|choice| choice.id.as_str()),
        Some("direct")
    );
    assert!(space.refuse("direct"));
    assert!(space.is_closed("direct"));
    assert!(!space.reweight("direct", 1000));
    assert!(!space.admit(AdmissibleChoice::new("direct", 1000, 11)));
    assert_eq!(space.losses(), 1);
    assert_ne!(space.history_hash(), history_before);
    let before_repair = space.history_hash();
    assert!(space.repair("gentle", AdmissibleChoice::new("gentle_supported", 700, 14)));
    assert!(space.is_closed("gentle"));
    assert!(
        space
            .choices()
            .iter()
            .any(|choice| choice.id == "gentle_supported")
    );
    assert_ne!(space.history_hash(), before_repair);
    assert_eq!(space.losses(), 2);
    assert!(!space.repair("missing", AdmissibleChoice::new("other", 500, 15)));
    let summary = space.summary();
    assert_eq!(summary.admitted, 2);
    assert_eq!(summary.refused, 2);
    assert_eq!(summary.losses, 2);
    assert_eq!(summary.best.as_deref(), Some("gentle_supported"));
}

#[test]
fn reachability_distortion_detects_collapsed_futures() {
    assert_eq!(distortion_milli(&[(1, 10), (1, 10)]), 0);
    assert_eq!(distortion_milli(&[(1, 10), (1, 20)]), 1000);
    assert_eq!(distortion_milli(&[(1, 10), (2, 10)]), 0);
    assert_eq!(distortion_milli(&[(1, 10), (1, 10), (1, 20)]), 666);
    let mut left = AdmissibilitySpace::new();
    let mut right = AdmissibilitySpace::new();
    left.admit(AdmissibleChoice::new("plan", 500, 1));
    right.admit(AdmissibleChoice::new("plan", 500, 2));
    assert_ne!(left.future_signature(), right.future_signature());
}

#[test]
fn anastasia_receives_greeting_and_reports_new_layer() {
    let root = temp_root("hello");
    let mut workspace = GlobalWorkspace::new();
    let events = vec![console_message("Привет, Настя! Как ты?")];
    let report = workspace.run_tick(&root, &events, &[], "привет, Настя", false);
    assert!(report.somatic.is_some());
    assert!(report.geodesic.is_some());
    assert!(report.contract.contains("contract:"));
    assert!(report.contract.contains("impulse="));
    assert!(report.admissibility.admitted > 0);
    assert!(report.admissibility.refused > 0);
    assert!(report.admissibility.best.is_some());
    assert!(report.semantic.generation > 0);
    assert!(report.thinking.passes >= 2);
    assert!(workspace.geodesic_steps() >= 2);
    assert!(workspace.prediction_ticks() >= 2);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn workspace_reports_geodesic_and_admissibility() {
    let root = temp_root("geodesic");
    let mut workspace = GlobalWorkspace::new();
    let plans = vec![
        PlanCandidate::new("edit-test", "tests/evil.rs", "fn x() {}", 900, 900),
        PlanCandidate::new("edit-safe", "crates/demo.rs", "fn x() {}", 500, 100),
    ];
    let report = workspace.run_tick(&root, &[], &plans, "", false);
    assert!(report.geodesic.is_some());
    assert!(report.geodesic.as_ref().is_some_and(|step| {
        step.synchronization >= 0.0
            && step.synchronization <= 1.0
            && step.energy >= 0.0
            && step.energy <= 2.0
    }));
    assert_eq!(report.admissibility.admitted, 1);
    assert_eq!(report.admissibility.refused, 1);
    assert_eq!(report.admissibility.best.as_deref(), Some("edit-safe"));
    assert_eq!(report.thinking.trace.len(), report.thinking.passes);
    assert!(
        report
            .geodesic
            .as_ref()
            .is_some_and(|step| step.isomer_tag != 0)
    );
    assert!(workspace.geodesic_steps() >= 2);
    assert!(workspace.geodesic_path_len() >= 2);
    assert!(report.semantic.total_losses > 0);
    let _ = std::fs::remove_dir_all(&root);
}
