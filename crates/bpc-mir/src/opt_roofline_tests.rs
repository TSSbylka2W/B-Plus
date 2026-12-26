use crate::opt_roofline::{BoundVerdict, RooflineModel, analyze_roofline, evaluate_roofline};
use crate::opt_stage5_tests::{function, lower_raw, optimized};
use crate::opt_telemetry::take_opt_report;

const MEMORY_LOOP: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8]i64 = [1; 8]\n\
    var b: [8]i64 = [0; 8]\n\
    for i in 0..n {\n\
        b[i] = a[i] + 1\n\
    }\n\
    return b[7]\n\
    }\n\
    fn main() { print_i64(work(7)) }\n";

const COMPUTE_LOOP: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8]i64 = [1; 8]\n\
    for i in 0..n {\n\
        a[i] = (((a[i] * 3 + 5) * 7 + 11) * 13 + 17) * 19 + 23\n\
    }\n\
    return a[7]\n\
    }\n\
    fn main() { print_i64(work(7)) }\n";

fn test_model(l1_bytes: i64) -> RooflineModel {
    RooflineModel {
        alu_peak: 8,
        simd_peak: 64,
        l1_bandwidth: 64,
        l2_bandwidth: 32,
        l1_bytes,
        l2_bytes: 1 << 20,
    }
}

fn prepared(source: &str) -> crate::ir::MirProgram {
    let mut program = lower_raw(source);
    for function in &mut program.functions {
        if !function.secret {
            crate::opt::optimize_function_before_polyhedral(function);
        }
    }
    program
}

#[test]
fn evaluates_memory_and_compute_roof_points() {
    let model = test_model(1024);
    let l1 = evaluate_roofline(&model, 1, 16, 128);
    assert_eq!(l1.verdict, BoundVerdict::MemoryBoundL1);
    assert_eq!(l1.intensity_milli, 62);
    assert_eq!(l1.peak_flops_per_cycle_milli, 4_000);
    let l2 = evaluate_roofline(&model, 1, 16, 4096);
    assert_eq!(l2.verdict, BoundVerdict::MemoryBoundL2);
    assert_eq!(l2.intensity_milli, 62);
    assert_eq!(l2.peak_flops_per_cycle_milli, 2_000);
    let alu = evaluate_roofline(&model, 8, 16, 128);
    assert_eq!(alu.verdict, BoundVerdict::ComputeBoundAlu);
    assert_eq!(alu.intensity_milli, 500);
    assert_eq!(alu.peak_flops_per_cycle_milli, 8_000);
    let simd = evaluate_roofline(&model, 32, 16, 128);
    assert_eq!(simd.verdict, BoundVerdict::ComputeBoundSimd);
    assert_eq!(simd.intensity_milli, 2_000);
    assert_eq!(simd.peak_flops_per_cycle_milli, 64_000);
}

#[test]
fn analyze_reports_memory_bound_loop() {
    let program = prepared(MEMORY_LOOP);
    let work = function(&program, "work");
    let model = test_model(4096);
    let reports = analyze_roofline(work, &model);
    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert_eq!(report.function, "work");
    assert_eq!(report.depth, 1);
    assert_eq!(report.flops, 1);
    assert_eq!(report.bytes, 16);
    assert_eq!(report.intensity_milli, 62);
    assert_eq!(report.verdict, BoundVerdict::MemoryBoundL1);
    assert_eq!(report.peak_flops_per_cycle_milli, 4_000);
    assert!(report.working_set_bytes > 0);
}

#[test]
fn analyze_reports_compute_bound_loop() {
    let program = prepared(COMPUTE_LOOP);
    let work = function(&program, "work");
    let model = test_model(4096);
    let reports = analyze_roofline(work, &model);
    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert_eq!(report.function, "work");
    assert_eq!(report.flops, 8);
    assert_eq!(report.bytes, 16);
    assert_eq!(report.intensity_milli, 500);
    assert_eq!(report.verdict, BoundVerdict::ComputeBoundAlu);
    assert_eq!(report.peak_flops_per_cycle_milli, 8_000);
    assert!(report.working_set_bytes > 0);
}

#[test]
fn opt_report_renders_memory_and_compute_verdicts() {
    let _ = optimized(MEMORY_LOOP);
    let report = take_opt_report();
    let rendered = report.render();
    assert!(
        report
            .roofline
            .iter()
            .any(|entry| entry.function == "work" && entry.verdict == BoundVerdict::MemoryBoundL1)
    );
    assert!(rendered.contains("roofline work depth=1"));
    assert!(rendered.contains("memory-bound (L1)"));
    let _ = optimized(COMPUTE_LOOP);
    let report = take_opt_report();
    let rendered = report.render();
    let compute = report.roofline.iter().any(|entry| {
        entry.function == "work"
            && matches!(
                entry.verdict,
                BoundVerdict::ComputeBoundAlu | BoundVerdict::ComputeBoundSimd
            )
    });
    assert!(compute, "missing compute-bound roofline report");
    assert!(rendered.contains("compute-bound ("));
}
