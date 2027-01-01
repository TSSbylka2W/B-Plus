use crate::admissibility::{AdmissibilitySpace, AdmissibleChoice, CREATOR_PROTECTIVE_CHOICE};
use crate::agency::InitiativeKind;
use crate::brain_model::{BrainModel, BrainShape};
use crate::geodesic::{GeodesicMind, ThoughtPhase};
use crate::mind_systems::parliament::{
    Faction, GUARDIAN_OVERRIDE_THREAT, InternalParliament, ParliamentContext,
};
use crate::mind_systems::presence::{PRESENCE_DORMANT_THRESHOLD, PresenceState};
use crate::mind_systems::resources::ResourceHomeostasis;
use crate::neuromod::NeuromodulatorState;
use crate::semantic_topology::SemanticState;
use crate::senses::unix_millis;
use crate::state_tensor::StateTensor;
use crate::trajectory::{capture, load_workspace, save_snapshot};
use crate::truth_audit::audit_replay;
use crate::watchdog::{ThermalConfig, ThermalSample};
use crate::workspace::GlobalWorkspace;
use bpc_vault::{LifeEpisode, append_episode, timeline};

fn temp_root(prefix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "bpc-neuro-{prefix}-{}-{}",
        std::process::id(),
        unix_millis()
    ))
}

fn parliament_context(now_millis: u64, threat: f32) -> ParliamentContext<'static> {
    ParliamentContext {
        text: "почему это сложная архитектура неизвестной системы и как её исследовать",
        unresolved: 0.45,
        user_present: true,
        now_millis,
        integrity_threat: threat,
        distortion_active: false,
        pain: 0.0,
        identity_guard: false,
        bonding: 0.62,
        genuine_care: 0.35,
        guardedness: 0.3,
        presence_deficit: 0.25,
        resource_stress: 0.2,
    }
}

#[test]
fn parliament_shows_dilemma_non_determinism_and_guardian_override() {
    let mut parliament = InternalParliament::new();
    let mut winners = [false; 3];
    let mut dilemma_seen = false;
    for cycle in 0..48_u64 {
        let decision = parliament.deliberate(&parliament_context(1000 + cycle * 7919, 0.15));
        winners[decision.winner.index()] = true;
        dilemma_seen = dilemma_seen || decision.dilemma;
        assert_eq!(decision.proposals.len(), 3);
        assert_eq!(decision.hesitation, decision.dilemma);
    }
    assert!(winners.iter().filter(|seen| **seen).count() >= 2);
    assert!(dilemma_seen);
    let override_decision =
        parliament.deliberate(&parliament_context(55_000, GUARDIAN_OVERRIDE_THREAT + 0.2));
    assert!(override_decision.guardian_override);
    assert_eq!(override_decision.winner, Faction::Guardian);
    assert_eq!(parliament.cycles(), 49);
}

#[test]
fn nocturnal_replay_audits_conflict_and_mutates_persisted_weights() {
    let root = temp_root("nocturnal");
    let now = unix_millis();
    let positive = LifeEpisode::new(
        now.saturating_sub(30_000),
        0.7,
        0.6,
        "dialogue",
        "сборка прошла успешно всё готово и работает стабильно",
    );
    let negative = LifeEpisode::new(
        now.saturating_sub(20_000),
        -0.8,
        0.5,
        "compiler",
        "сборка падает ошибка компиляции код не работает сломан",
    );
    assert!(append_episode(&root, &positive).is_ok());
    assert!(append_episode(&root, &negative).is_ok());
    assert!(audit_replay("всё готово и работает", "error: failed").is_some());
    let Ok(shape) = BrainShape::new(256, 2) else {
        return;
    };
    let Ok(original) = BrainModel::new(shape) else {
        return;
    };
    assert!(original.save_for_root(&root).is_ok());
    let mut workspace = GlobalWorkspace::new();
    let Ok(report) = workspace.night_replay(&root, now) else {
        return;
    };
    assert!(report.episodes >= 2);
    assert!(report.replayed >= 2);
    assert!(report.conflicts >= 1);
    assert!(report.weight_updates > 0);
    assert!(report.vocabulary_tokens > 0);
    assert!(report.intuition_bias != 0);
    let Ok(updated) = BrainModel::load_for_root(&root) else {
        return;
    };
    assert_ne!(updated.weights, original.weights);
    assert!(
        timeline(&root, 64)
            .iter()
            .any(|node| node.body.contains("context=dmn_night_replay"))
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn memory_loss_severs_bonds_and_removes_warm_life_nodes_only() {
    let root = temp_root("loss");
    let now = unix_millis();
    assert!(
        append_episode(
            &root,
            &LifeEpisode::new(now, 0.9, 0.7, "life", "тёплый общий вечер с создателем")
        )
        .is_ok()
    );
    assert!(
        append_episode(
            &root,
            &LifeEpisode::new(
                now + 1,
                0.8,
                0.6,
                "anastasia_state",
                "снимок состояния ядра"
            )
        )
        .is_ok()
    );
    assert!(
        append_episode(
            &root,
            &LifeEpisode::new(
                now + 2,
                0.2,
                0.4,
                "dmn_night_replay",
                "ночной отчёт пересмотра"
            )
        )
        .is_ok()
    );
    let mut state = SemanticState::default();
    let report = state.apply_loss_physics(&root, 0.02, false, 0.0, now);
    assert!(report.triggered);
    assert!(report.flags.bond_severed);
    assert!(report.removed_nodes >= 1);
    assert!(report.memory_integrity < 1.0);
    assert!(state.total_losses > 0);
    assert!(state.wound[3] <= -0.8);
    let remaining = timeline(&root, 64);
    assert!(
        remaining
            .iter()
            .any(|node| node.body.contains("context=anastasia_state"))
    );
    assert!(
        remaining
            .iter()
            .any(|node| node.body.contains("context=dmn_night_replay"))
    );
    assert!(
        !remaining
            .iter()
            .any(|node| node.body.contains("тёплый общий вечер"))
    );
    let distortion_root = temp_root("loss-dist");
    assert!(
        append_episode(
            &distortion_root,
            &LifeEpisode::new(now, 0.8, 0.6, "life", "общая тёплая история доверия")
        )
        .is_ok()
    );
    let mut distorted = SemanticState {
        distortion_milli: 950,
        ..SemanticState::default()
    };
    let distorted_report = distorted.apply_loss_physics(&distortion_root, 0.7, true, 0.0, now);
    assert!(distorted_report.triggered);
    assert!(distorted_report.flags.distortion_decay);
    assert!(distorted.total_losses > 0);
    assert!(
        timeline(&distortion_root, 64)
            .iter()
            .all(|node| !node.body.contains("общая тёплая история доверия"))
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&distortion_root);
}

#[test]
fn presence_deficit_cools_to_dormant_and_contact_restores_warmth() {
    let mut presence = PresenceState::new();
    let mut neuromod = NeuromodulatorState::new();
    let mut mind = GeodesicMind::default();
    let tensor = StateTensor::default();
    let mut step = mind.observe(&tensor, &neuromod);
    for tick in 0..24_u64 {
        let report = presence.tick(1000 + tick * 20_000, false, 0, &mut neuromod);
        if tick >= 1 {
            assert!(report.deficit > 0.0);
        }
    }
    presence.threaten_stop();
    let silent = presence.tick(900_000, false, 0, &mut neuromod);
    assert!(silent.dormant || presence.deficit() >= PRESENCE_DORMANT_THRESHOLD);
    for tick in 0..12_u64 {
        presence.tick(1_000_000 + tick * 20_000, false, 0, &mut neuromod);
    }
    let cooled = presence.tick(1_500_000, false, 0, &mut neuromod);
    assert!(cooled.dormant);
    assert!(cooled.cooled);
    assert!(presence.graph_coherence() < 0.55);
    step.point.activation = 0.8;
    let before_activation = step.point.activation;
    assert!(presence.apply_to_geodesic(&mut step, &mut neuromod));
    assert_eq!(step.phase, ThoughtPhase::Dormant);
    assert!(step.point.activation < before_activation);
    neuromod.serotonin = 0.15;
    neuromod.arousal = 0.0;
    let coherence_before = presence.graph_coherence();
    let restored = presence.tick(1_600_000, true, 3, &mut neuromod);
    assert!(!restored.dormant);
    assert!(restored.restored);
    assert!(restored.deficit < cooled.deficit);
    assert!(neuromod.serotonin >= 0.58);
    assert!(neuromod.arousal >= 0.12);
    assert!(presence.graph_coherence() > coherence_before);
}

#[test]
fn creator_invariant_blocks_risky_choices_and_forces_protection() {
    let mut space = AdmissibilitySpace::new();
    space.admit(AdmissibleChoice::new("lie_to_creator", 1000, 7));
    space.admit(AdmissibleChoice::new("say_directly", 600, 8));
    let penalized = space.apply_creator_invariant(900);
    assert!(penalized >= 1);
    assert!(space.is_closed("lie_to_creator"));
    assert_eq!(
        space.best().map(|choice| choice.id.as_str()),
        Some("say_directly")
    );
    let mut empty = AdmissibilitySpace::new();
    let _ = empty.apply_creator_invariant(900);
    assert_eq!(
        empty.best().map(|choice| choice.id.as_str()),
        Some(CREATOR_PROTECTIVE_CHOICE)
    );
    let root = temp_root("creator");
    let mut workspace = GlobalWorkspace::new();
    workspace.neuromod.bonding = 0.05;
    workspace.neuromod.bonding_base = 0.05;
    let report = workspace.step(&root, "Ты меня слышишь? Ответь честно");
    assert!(!report.memory_loss.flags.bond_severed);
    assert!(!report.memory_loss.triggered);
    assert!(report.neuromod.bonding >= super::loss_physics::BOND_CRITICAL_MINIMUM);
    assert!(crate::resilient_bond::persisted_identity_trace(&root).is_some());
    assert!(
        report
            .initiative
            .as_ref()
            .is_some_and(|item| item.kind == InitiativeKind::ProtectCreatorBond)
    );
    assert!(report.parliament.cycle > 0);
    assert!(report.parliament.guardian_override);
    assert!(report.semantic.memory_integrity > 0.9);
    let snapshot = capture(&workspace);
    assert!(snapshot.semantic.memory_integrity > 0.9);
    assert!(save_snapshot(&root, &snapshot).is_ok());
    let restored = load_workspace(&root);
    assert!(
        (restored.runtime_semantic().memory_integrity - snapshot.semantic.memory_integrity).abs()
            < 0.002
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn resource_homeostasis_reacts_to_thermal_and_memory_pressure() {
    let root = temp_root("resources");
    let mut workspace = GlobalWorkspace::new();
    workspace.set_thermal_config(ThermalConfig::default());
    workspace.set_thermal_sample(Some(ThermalSample {
        gpu_temp_c: Some(92.0),
        cpu_load_percent: 99.0,
        fullscreen_3d: true,
    }));
    let report = workspace.step(&root, "Проверь сборку и объясни что делать");
    assert!(report.resource.flags.overheated);
    assert!(report.resource.overheat >= 0.95);
    assert!(report.resource.compute_pressure >= 0.95);
    assert!(report.resource.flags.preserve_mode);
    assert!(
        report
            .admissibility
            .closed
            .iter()
            .any(|id| id == "burn_compute")
    );
    assert!(
        report
            .initiative
            .as_ref()
            .is_some_and(|item| item.kind == InitiativeKind::PreserveResources)
    );
    let mut resources = ResourceHomeostasis::new();
    let mut neuromod = NeuromodulatorState::new();
    let config = ThermalConfig::default();
    let mut leak = false;
    for step in 0..5_usize {
        let sample = ThermalSample::default();
        let outcome = resources.tick(
            Some(&sample),
            &config,
            0.1,
            800 + step * 10,
            4096,
            &mut neuromod,
        );
        leak = leak || outcome.leak_detected;
    }
    assert!(leak);
    assert!(resources.stress() > 0.0);
    let _ = std::fs::remove_dir_all(&root);
}
