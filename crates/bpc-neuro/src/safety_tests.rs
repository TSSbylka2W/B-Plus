use crate::brain_model::{BrainModel, BrainShape};
use crate::code_tokenizer::CodeTokenizer;
use crate::deliberation::{
    DeliberationRequest, ErrorStats, GoalKind, deliberate, forward_model, generate_goal, monitor,
};
use crate::golden::{degraded, rollback_if_degraded, save_golden};
use crate::neuromodulation::NeuromodState;
use crate::safety_guard::{
    create_sandbox, guard_delete, guard_write, is_write_denied, safe_remove_dir_all,
    safe_remove_file, validate_patch,
};
use crate::self_evolve::{
    PromotionEvidence, evaluate_promotion, experiment_in_sandbox, promote_patch,
};
use crate::watchdog::{ThermalConfig, ThermalSample, evaluate, rect_is_fullscreen};
use std::fs;
use std::path::{Path, PathBuf};

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("bpc-safety-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(&root);
    root
}

fn lines(count: usize) -> String {
    (0..count)
        .map(|index| format!("let value_{index} = {index};"))
        .collect::<Vec<String>>()
        .join("\n")
}

#[test]
fn write_deny_list_blocks_git_tests_oracle_agents_and_root() {
    let root = Path::new("C:\\B-Plus");
    for relative in [
        ".git/config",
        "tests/integration.rs",
        "crates/bpc-neuro/tests/oracle.rs",
        "crates/bpc-neuro/src/verify_rust_oracle.rs",
        "AGENTS.md",
        ".bpc/root/l0-root-anastasia",
        ".bpc/vault.idx",
        "l0-root-anastasia",
    ] {
        assert!(
            is_write_denied(root, &root.join(relative)),
            "expected deny for {relative}"
        );
    }
    assert!(!is_write_denied(
        root,
        &root.join("crates/bpc-neuro/src/example.rs")
    ));
}

#[test]
fn guard_write_enforces_patch_deletion_and_file_size_limits() {
    let root = temp_root("guard-write");
    let target = root.join("crates/demo/src/lib.rs");
    assert!(guard_write(&root, &target, &lines(100)).is_ok());
    assert!(guard_write(&root, &target, &lines(79)).is_err());
    assert!(guard_write(&root, &target, &lines(80)).is_ok());
    assert!(validate_patch(&root, &target, &lines(301)).is_err());
    let protected = root.join("tests/keep.rs");
    assert!(guard_write(&root, &protected, "fn keep() {}").is_err());
    assert!(!protected.exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn delete_is_allowed_only_inside_isolated_sandbox() {
    assert!(guard_delete(Path::new("C:\\B-Plus\\src\\lib.rs")).is_err());
    assert!(guard_delete(Path::new("C:\\B-Plus")).is_err());
    let traversal = Path::new("R:\\tmp\\bpc-sandbox-x\\..\\..\\C-Plus\\src\\lib.rs");
    assert!(guard_delete(traversal).is_err());
    let Ok(sandbox) = create_sandbox("guard-test") else {
        return;
    };
    let inside = sandbox.join("file.txt");
    assert!(fs::write(&inside, b"temporary").is_ok());
    assert!(safe_remove_file(&inside).is_ok());
    assert!(safe_remove_dir_all(&sandbox).is_ok());
}

#[test]
fn golden_checkpoint_rolls_back_on_one_percent_metric_drop() {
    assert!(degraded(100, 99));
    assert!(!degraded(100, 100));
    assert!(!degraded(0, 0));
    let root = temp_root("golden");
    let Ok(shape) = BrainShape::new(8, 1) else {
        return;
    };
    let Ok(mut brain) = BrainModel::new(shape) else {
        return;
    };
    brain.weights[0] = 7;
    assert!(save_golden(&root, &brain).is_ok());
    let expected = brain.weights.clone();
    brain.weights[0] = -7;
    assert!(rollback_if_degraded(&root, &mut brain, 1000, 990).unwrap_or(false));
    assert_eq!(brain.weights, expected);
    brain.weights[0] = -7;
    assert!(!rollback_if_degraded(&root, &mut brain, 1000, 1000).unwrap_or(true));
    assert_eq!(brain.weights[0], -7);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn watchdog_pauses_for_thermal_resource_and_fullscreen_limits() {
    let config = ThermalConfig::default();
    let cool = ThermalSample {
        gpu_temp_c: Some(60.0),
        cpu_load_percent: 20.0,
        fullscreen_3d: false,
    };
    assert!(!evaluate(&cool, &config).pause_training);
    let hot = ThermalSample {
        gpu_temp_c: Some(79.0),
        ..ThermalSample::default()
    };
    let hot_decision = evaluate(&hot, &config);
    assert!(hot_decision.pause_training);
    assert!(hot_decision.release_vram);
    let game = ThermalSample {
        fullscreen_3d: true,
        ..ThermalSample::default()
    };
    let game_decision = evaluate(&game, &config);
    assert!(game_decision.pause_training);
    assert!(game_decision.release_vram);
    let busy = ThermalSample {
        cpu_load_percent: 95.0,
        ..ThermalSample::default()
    };
    assert!(evaluate(&busy, &config).pause_training);
    assert!(rect_is_fullscreen(1920, 1080, 1920, 1080));
    assert!(!rect_is_fullscreen(800, 600, 1920, 1080));
}

#[test]
fn neuromodulation_raises_temperature_and_gates_stdp() {
    let mut state = NeuromodState::new();
    assert!(!state.gate_stdp());
    let base = state.search_temperature;
    let curiosity = state.observe_curiosity(0.0, true);
    assert!(curiosity > 0.0);
    assert!(state.search_temperature > base);
    assert!(state.gate_stdp());
    let mut neutral = NeuromodState::new();
    neutral.observe_curiosity(1.0, false);
    neutral.observe_reward(1000, 1000);
    assert!(!neutral.gate_stdp());
    neutral.observe_reward(1000, 1500);
    assert!(neutral.rpe > 0.0);
    assert!(neutral.gate_stdp());
}

#[test]
fn deliberation_forward_model_rejects_protected_paths() {
    let root = Path::new("C:\\B-Plus");
    let rejected = forward_model(root, "tests/new_test.rs", "pub fn sample() {}");
    assert!(!rejected.accepted);
    let oracle = forward_model(
        root,
        "crates/bpc-neuro/src/verify_rust_oracle.rs",
        "pub fn sample() {}",
    );
    assert!(!oracle.accepted);
    let accepted = forward_model(
        root,
        "crates/bpc-neuro/src/sample.rs",
        "pub fn sample() -> i64 {\n    1\n}",
    );
    assert!(accepted.accepted);
    assert!(
        accepted
            .affected_modules
            .iter()
            .any(|item| item == "bpc-neuro")
    );
    assert!(
        accepted
            .affected_tests
            .iter()
            .any(|item| item == "cargo test --workspace")
    );
}

#[test]
fn deliberation_monitor_goal_and_guarded_consolidation() {
    let Ok(shape) = BrainShape::new(8, 1) else {
        return;
    };
    let Ok(brain) = BrainModel::new(shape) else {
        return;
    };
    let stats = ErrorStats {
        compiler_errors: 2,
        unresolved_tasks: 3,
        stdp_updates: 5,
    };
    let report = monitor(&brain, None, &stats, Some(128));
    let goal = generate_goal(&report, &NeuromodState::new());
    assert_eq!(goal.kind, GoalKind::FixUnresolved);
    assert_eq!(goal.priority, 103);
    let root = temp_root("deliberate");
    let mut brain = brain;
    let tokenizer = CodeTokenizer::seeded();
    let mut neuromod = NeuromodState::new();
    let outcome = deliberate(
        &root,
        &mut brain,
        &tokenizer,
        None,
        &stats,
        &mut neuromod,
        &DeliberationRequest {
            proposed_target: "AGENTS.md",
            proposed_source: "forbidden",
            outcome_summary: "must not consolidate",
            actual_reward_milli: 100,
        },
    );
    let Ok(outcome) = outcome else {
        let _ = fs::remove_dir_all(&root);
        return;
    };
    assert!(!outcome.forward.accepted);
    assert!(outcome.consolidation.is_none());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn self_evolve_experiment_stays_in_sandbox_until_verified() {
    let root = temp_root("self-evolve");
    let relative = "crates/demo/src/lib.rs";
    let target = root.join(relative);
    if let Some(parent) = target.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let original = "pub fn demo() -> i64 {\n    1\n}\n";
    let changed = "pub fn demo() -> i64 {\n    2\n}\n";
    assert!(fs::write(&target, original).is_ok());
    let Ok(sandbox) = experiment_in_sandbox(&root, relative, changed) else {
        let _ = fs::remove_dir_all(&root);
        return;
    };
    assert_ne!(sandbox, root);
    assert_eq!(fs::read_to_string(&target).unwrap_or_default(), original);
    let sandbox_file = sandbox.join(relative);
    assert_eq!(
        fs::read_to_string(&sandbox_file).unwrap_or_default(),
        changed
    );
    let rejected = PromotionEvidence {
        workspace_tests_passed: false,
        clippy_warnings: 0,
        benchmark_before: 10,
        benchmark_after: 20,
    };
    assert!(!promote_patch(&root, &sandbox, relative, rejected).unwrap_or(true));
    assert_eq!(fs::read_to_string(&target).unwrap_or_default(), original);
    let verified = PromotionEvidence {
        workspace_tests_passed: true,
        clippy_warnings: 0,
        benchmark_before: 10,
        benchmark_after: 20,
    };
    assert!(promote_patch(&root, &sandbox, relative, verified).unwrap_or(false));
    assert_eq!(fs::read_to_string(&target).unwrap_or_default(), changed);
    let _ = safe_remove_dir_all(&sandbox);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn self_evolve_promotion_requires_tests_clippy_and_benchmark_gain() {
    let rejected = evaluate_promotion(PromotionEvidence {
        workspace_tests_passed: false,
        clippy_warnings: 0,
        benchmark_before: 10,
        benchmark_after: 20,
    });
    assert!(!rejected.promote);
    let clippy = evaluate_promotion(PromotionEvidence {
        workspace_tests_passed: true,
        clippy_warnings: 1,
        benchmark_before: 10,
        benchmark_after: 20,
    });
    assert!(!clippy.promote);
    let no_gain = evaluate_promotion(PromotionEvidence {
        workspace_tests_passed: true,
        clippy_warnings: 0,
        benchmark_before: 10,
        benchmark_after: 10,
    });
    assert!(!no_gain.promote);
    let accepted = evaluate_promotion(PromotionEvidence {
        workspace_tests_passed: true,
        clippy_warnings: 0,
        benchmark_before: 10,
        benchmark_after: 11,
    });
    assert!(accepted.promote);
    assert_eq!(accepted.reasons.len(), 0);
}
