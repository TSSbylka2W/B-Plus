use super::{
    CareSignals, PROACTIVE_CARE_COOLDOWN_CYCLES, ProactiveCareMonitor,
};

#[test]
fn proactive_care_reacts_to_creator_overload_and_respects_cooldown() {
    let mut monitor = ProactiveCareMonitor::new();
    let overloaded = CareSignals {
        file_changes: 9,
        cpu_load_percent: 91.0,
        thermal_pause: true,
        effort: 0.8,
        frustration: 3,
        compiler_errors: 2,
        idle_cycles: 0,
        resource_stress: 0.7,
        goal_ready: true,
    };
    let first = monitor.observe(overloaded);
    assert!(first.is_some());
    if let Some(action) = first {
        assert_eq!(action.target, "compiler_bottleneck");
        assert!(action.reason.contains("frustration=3"));
        assert!(action.urgency >= 0.55);
    }
    let immediate = monitor.observe(overloaded);
    assert!(immediate.is_none());
    let mut later = None;
    for _ in 0..PROACTIVE_CARE_COOLDOWN_CYCLES {
        if let Some(action) = monitor.observe(overloaded)
            && later.is_none()
        {
            later = Some(action);
        }
    }
    assert!(later.is_some());
    assert_eq!(monitor.actions(), 2);
}

#[test]
fn calm_rhythm_does_not_generate_initiative() {
    let mut monitor = ProactiveCareMonitor::new();
    let calm = CareSignals {
        file_changes: 1,
        cpu_load_percent: 12.0,
        thermal_pause: false,
        effort: 0.05,
        frustration: 0,
        compiler_errors: 0,
        idle_cycles: 2,
        resource_stress: 0.05,
        goal_ready: true,
    };
    for _ in 0..12 {
        assert!(monitor.observe(calm).is_none());
    }
    assert_eq!(monitor.actions(), 0);
}
