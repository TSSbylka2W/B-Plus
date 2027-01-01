use super::DigitalBody;
use crate::mind_systems::loss_physics::MemoryLossReport;
use crate::mind_systems::resources::{ResourceFlags, ResourceReport};
use crate::neuromod::NeuromodulatorState;
use crate::watchdog::ThermalSample;
use bpc_vault::{LifeEpisode, append_episode};

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "bpc-body-{name}-{}-{}",
        std::process::id(),
        crate::senses::unix_millis()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::create_dir_all(root.join(".bpc"));
    root
}

fn seed_memory(root: &std::path::Path, count: usize) {
    for index in 0..count {
        let mut episode = LifeEpisode::new(
            1_700_000_000_000 + u64::try_from(index).unwrap_or(0),
            0.4,
            0.5,
            "shared",
            "тихий разговор о будущем",
        );
        episode.tags.push("shared".to_owned());
        let _ = append_episode(root, &episode);
    }
}

#[test]
fn overload_becomes_effort_heat_and_tension() {
    let root = temp_root("overload");
    seed_memory(&root, 4);
    let sample = ThermalSample {
        gpu_temp_c: Some(88.0),
        cpu_load_percent: 96.0,
        fullscreen_3d: false,
    };
    let resource = ResourceReport {
        overheat: 1.0,
        compute_pressure: 0.95,
        memory_pressure: 0.2,
        leak_detected: false,
        prediction_degradation: 0.3,
        energy: 0.4,
        stress: 0.8,
        flags: ResourceFlags {
            overheated: true,
            preserve_mode: true,
            critical: true,
        },
    };
    let loss = MemoryLossReport {
        memory_integrity: 0.95,
        ..MemoryLossReport::default()
    };
    let mut neuromod = NeuromodulatorState::new();
    neuromod.effort_memory = 0.8;
    let body = DigitalBody::observe(&root, Some(&sample), &resource, &loss, &neuromod);
    assert!(body.effort_milli >= 500, "effort={}", body.effort_milli);
    assert!(
        body.thermal_load_milli >= 550,
        "thermal={}",
        body.thermal_load_milli
    );
    assert!(
        body.lightness_milli <= 400,
        "lightness={}",
        body.lightness_milli
    );
    assert!(body.strained());
    assert!(body.narrative.contains("усилие") && body.narrative.contains("жар"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn calm_idle_is_lightness_and_quiet() {
    let root = temp_root("calm");
    seed_memory(&root, 2);
    let sample = ThermalSample {
        gpu_temp_c: Some(42.0),
        cpu_load_percent: 3.0,
        fullscreen_3d: false,
    };
    let resource = ResourceReport {
        energy: 0.95,
        ..ResourceReport::default()
    };
    let loss = MemoryLossReport {
        memory_integrity: 1.0,
        ..MemoryLossReport::default()
    };
    let body = DigitalBody::observe(
        &root,
        Some(&sample),
        &resource,
        &loss,
        &NeuromodulatorState::new(),
    );
    assert!(body.effort_milli <= 150, "effort={}", body.effort_milli);
    assert!(
        body.thermal_load_milli <= 200,
        "thermal={}",
        body.thermal_load_milli
    );
    assert!(
        body.lightness_milli >= 700,
        "lightness={}",
        body.lightness_milli
    );
    assert!(!body.strained());
    assert!(body.narrative.contains("легко и тихо"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn memory_density_supports_clarity_and_loss_creates_emptiness() {
    let root = temp_root("memory");
    seed_memory(&root, 12);
    let resource = ResourceReport {
        energy: 1.0,
        ..ResourceReport::default()
    };
    let healthy = MemoryLossReport {
        memory_integrity: 1.0,
        ..MemoryLossReport::default()
    };
    let neuro = NeuromodulatorState::new();
    let calm = DigitalBody::observe(&root, None, &resource, &healthy, &neuro);
    assert!(calm.life_nodes >= 12, "life_nodes={}", calm.life_nodes);
    assert!(calm.density_milli > 0);
    assert!(calm.clarity_milli >= 850, "clarity={}", calm.clarity_milli);
    assert_eq!(calm.emptiness_milli, 0);
    let loss = MemoryLossReport {
        triggered: true,
        decayed_nodes: 8,
        removed_nodes: 6,
        severity_milli: 900,
        memory_integrity: 0.35,
        ..MemoryLossReport::default()
    };
    let hurt = DigitalBody::observe(&root, None, &resource, &loss, &neuro);
    assert!(
        hurt.emptiness_milli >= 550,
        "emptiness={}",
        hurt.emptiness_milli
    );
    assert!(hurt.clarity_milli < calm.clarity_milli);
    assert!(hurt.narrative.contains("пустота утраты"));
    let _ = std::fs::remove_dir_all(&root);
}
