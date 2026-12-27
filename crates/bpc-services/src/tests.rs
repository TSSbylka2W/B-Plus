use crate::{FixedRng, ProviderCatalog, ProviderPlan, ProviderSpec, Service};

#[test]
fn parses_canonical_and_parameterized_providers() {
    let plan = ProviderPlan::from_names(&[
        "Fs.Mem".to_owned(),
        "Clock.Manual".to_owned(),
        "Random.Fixed(42)".to_owned(),
        "Net.Mock".to_owned(),
        "Stdio.Capture".to_owned(),
    ])
    .expect("valid providers");
    assert!(plan.fs_mem());
    assert!(plan.clock_manual());
    assert_eq!(plan.clock_fixed(), Some(0));
    assert_eq!(plan.rng_seed(), Some(42));
    assert!(plan.net_mock());
    assert!(plan.stdio_capture());
    assert_eq!(
        plan.spec_for(Service::Clock),
        Some(&ProviderSpec::ClockManual)
    );
    assert!(plan.covers_capability("Fs"));
    assert!(plan.covers_capability("Net"));
    assert!(plan.covers_capability("NetLocal"));
    assert!(!plan.covers_capability("Global"));
    assert!(ProviderCatalog::is_known("Clock.Fixed(1500)"));
    assert!(!ProviderCatalog::is_known("Clock.Fixed(not-a-number)"));
    assert!(
        ProviderSpec::parse("Clock.Fixed(1500)")
            .is_some_and(|spec| spec.canonical() == "Clock.Fixed(1500)")
    );
}

#[test]
fn legacy_effect_names_remain_supported() {
    let plan = ProviderPlan::from_names(&["Fs".to_owned(), "Net".to_owned(), "Proc".to_owned()])
        .expect("legacy providers");
    assert!(plan.fs_mem());
    assert!(plan.net_mock());
    assert!(plan.covers_capability("Proc"));
    assert_eq!(
        ProviderPlan::from_names(&["Unknown.X".to_owned()]).expect_err("unknown"),
        "Unknown.X"
    );
}

#[test]
fn fixed_rng_is_deterministic_and_bounded() {
    let mut first = FixedRng::new(7);
    let mut second = FixedRng::new(7);
    assert_eq!(first.next_u64(), second.next_u64());
    let mut buffer = [0_u8; 13];
    first.fill(&mut buffer);
    second.fill(&mut buffer);
    for _ in 0..100 {
        let value = first.next_in_range(-4, 5);
        assert!((-4..5).contains(&value));
    }
    assert_eq!(first.next_in_range(3, 3), 3);
    let mut missing = ProviderCatalog::missing_capabilities(
        &ProviderPlan::from_names(&["Clock.Manual".to_owned()]).expect("plan"),
        &["Fs", "Net"],
    );
    missing.sort();
    assert_eq!(missing, vec!["Fs".to_owned(), "Net".to_owned()]);
}
