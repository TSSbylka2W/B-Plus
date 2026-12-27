use bpc_verify::{
    CampaignConfig, DifferentialReport, Mismatch, Rng, generate, line_count, lower_source, mutate,
    run_campaign, shrink, verify_source,
};

#[test]
fn rng_is_deterministic_and_generated_programs_lower() {
    let mut left = Rng::new(42);
    let mut right = Rng::new(42);
    for _ in 0..8 {
        assert_eq!(left.next_u64(), right.next_u64());
    }
    for seed in 1..=32_u64 {
        let generated = generate(seed);
        assert!(
            generated.lines > 5,
            "generator output is suspiciously small"
        );
        assert!(
            lower_source(&generated.source, "generated.bplus").is_ok(),
            "seed {seed} failed to lower:\n{}",
            generated.source
        );
        let mutated = mutate(seed, seed + 1000);
        assert!(
            lower_source(&mutated.source, "mutated.bplus").is_ok(),
            "mutated seed {seed} failed to lower:\n{}",
            mutated.source
        );
    }
}

#[test]
fn vm_native_and_llvm_agree_on_generated_program() {
    let generated = generate(7);
    let report =
        verify_source(&generated.source, "generated.bplus").expect("generated program must lower");
    assert!(
        report.passed(),
        "differential mismatch: {:?}",
        report.mismatches
    );
    assert_eq!(report.checked, 1);
    assert!(report.engines_compared >= 2);
    assert!(
        report.skipped.iter().any(|note| note.starts_with("gpu:")),
        "gpu must be reported as skipped: {:?}",
        report.skipped
    );
    let axis = report.axis_report();
    assert!(axis.passed());
    assert!(axis.summary.contains("skipped"));
}

#[test]
fn campaign_compares_engines_and_records_skips() {
    let config = CampaignConfig {
        seed: 11,
        programs: 4,
        use_llvm: false,
        ..CampaignConfig::default()
    };
    let report = run_campaign(&config);
    assert!(
        report.passed(),
        "campaign mismatch: {:?}",
        report.mismatches
    );
    assert_eq!(report.checked, 4);
    assert_eq!(report.engines_compared, 2);
    assert!(report.skipped.iter().any(|note| note.starts_with("gpu:")));
    assert!(
        report
            .skipped
            .iter()
            .all(|note| !note.starts_with("native"))
    );
}

#[test]
fn shrinker_reduces_failing_source_to_five_lines() {
    let source = "fn helper(a: i64) -> i64 {\n\
        let b: i64 = a + 1\n\
        let c: i64 = b * 2\n\
        return c\n\
    }\n\
    fn main() {\n\
        let x: i64 = 3\n\
        let y: i64 = helper(x)\n\
        let bug: i64 = y ^ 0x5A5A\n\
        print_i64(y)\n\
        print_i64(bug)\n\
        print_i64(x)\n\
    }\n";
    let shrunk = shrink(source, 5, |candidate| candidate.contains("0x5A5A"));
    assert!(line_count(&shrunk) <= 5, "shrunk source:\n{shrunk}");
    assert!(shrunk.contains("0x5A5A"));
    assert!(shrunk.lines().count() <= 5);
}

#[test]
fn mismatch_report_exposes_shrunk_program() {
    let report = DifferentialReport {
        checked: 1,
        engines_compared: 2,
        skipped: vec!["gpu: unavailable".to_owned()],
        mismatches: vec![Mismatch {
            code: "V7-DIFF-MISMATCH",
            engine: "native-x64".to_owned(),
            detail: "output mismatch".to_owned(),
            source: "fn main() {\nprint_i64(1)\n}\n".to_owned(),
            shrunk: "fn main() { print_i64(1) }\n".to_owned(),
        }],
    };
    assert!(!report.passed());
    let axis = report.axis_report();
    assert_eq!(axis.findings.len(), 1);
    assert_eq!(axis.findings[0].code, "V7-DIFF-MISMATCH");
    assert_eq!(axis.findings[0].function, "native-x64");
    assert!(axis.findings[0].detail.contains("shrunk to 1 line(s)"));
    assert!(axis.summary.contains("gpu: unavailable"));
}
