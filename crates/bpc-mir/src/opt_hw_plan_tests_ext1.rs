use super::*;
#[test]
pub fn multiversion_skips_unproven_runtime_bound() {
    let source = "fn work(n: i64) -> i64 {\n\
        var a: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
        var total: i64 = 0\n\
        for i in 0..n {\n\
            total += a[i]\n\
        }\n\
        return total\n\
        }\n\
        fn main() { print_i64(work(7)) }\n";
    let program = before_polyhedral(source);
    let mut candidate = function(&program, "work").clone();
    let model = HwModel::detect();
    let builtins = builtin_map(&program);
    crate::opt_telemetry::reset_opt_report();
    assert!(!crate::opt_multiversion::split_loops_with_builtins(
        &mut candidate,
        &model,
        &builtins
    ));
    let report = crate::opt_telemetry::take_opt_report();
    let stats = report.passes["multiversion"].clone();
    assert!(stats.skipped >= 1);
    assert!(
        stats
            .skip_reasons
            .get("bound_unproven")
            .map_or(0, |count| *count)
            >= 1
    );
}
