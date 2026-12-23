use crate::PassStats;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_stage5_tests::lower_raw;
use crate::opt_telemetry::{reset_opt_report, take_opt_report};

fn lower_strict(source: &str) -> Option<crate::ir::MirProgram> {
    let parsed = bpc_parser::parse_program(source, "test.bplus").ok()?;
    let resolution = bpc_resolver::resolve_program(&parsed, "test.bplus").ok()?;
    let checked = bpc_typecheck::check_program(&parsed, &resolution, "test.bplus").ok()?;
    let analysis =
        bpc_strict::check_strict_with_analysis(&parsed, &resolution, &checked, "test.bplus")
            .ok()?;
    let hir = bpc_hir::lower_program_with_proven_indices(
        &parsed,
        &resolution,
        &checked,
        "test.bplus",
        analysis.proven_indices(),
    )
    .ok()?;
    let bir = bpc_bir::lower_program(&hir, "test.bplus").ok()?;
    crate::lower_program(&hir, &bir, "test.bplus").ok()
}

fn stats_for(program: Option<crate::ir::MirProgram>) -> PassStats {
    let Some(mut program) = program else {
        return PassStats::default();
    };
    reset_opt_report();
    crate::optimize_program(&mut program);
    let report = take_opt_report();
    report.passes.get("vectorize").cloned().unwrap_or_default()
}

fn vectorize_stats(source: &str) -> PassStats {
    stats_for(Some(lower_raw(source)))
}

fn strict_vectorize_stats(source: &str) -> PassStats {
    stats_for(lower_strict(source))
}

fn has_wide_vector(function: &MirFunction) -> bool {
    function.blocks.iter().any(|block| {
        block.instrs.iter().any(|instr| match instr {
            MirInstr::VectorBinary { ty, .. } => ty.vector_bytes() == Some(32),
            _ => false,
        })
    })
}

fn has_wide_copy(function: &MirFunction) -> bool {
    function.blocks.iter().any(|block| {
        block
            .instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::MemCopy { bytes: 32, .. }))
    })
}

const POINTER_ADD: &str = "fn add_ptr(a: *i32, b: *i32, out: *i32, n: i64) {\n\
    var i: i64 = 0\n\
    while i < n {\n\
        out[i] = a[i] + b[i]\n\
        i += 1\n\
    }\n\
    }\n\
    fn main() {\n\
        var a: [13]i32 = [1,2,3,4,5,6,7,8,9,10,11,12,13]\n\
        var b: [13]i32 = [13,12,11,10,9,8,7,6,5,4,3,2,1]\n\
        var o: [13]i32 = [0,0,0,0,0,0,0,0,0,0,0,0,0]\n\
        add_ptr((&mut a) as *i32, (&mut b) as *i32, (&mut o) as *i32, 13)\n\
        print_i64(o[12] as i64)\n\
    }\n";

const SLICE_SUM: &str = "fn sum(values: []i64) -> i64 {\n\
    var total: i64 = 0\n\
    var i: i64 = 0\n\
    while i < len(values) {\n\
        total += values[i]\n\
        i += 1\n\
    }\n\
    return total\n\
    }\n\
    fn main() {\n\
        var xs: [11]i64 = [1,2,3,4,5,6,7,8,9,10,11]\n\
        var s: []i64 = xs\n\
        print_i64(sum(s))\n\
    }\n";

const SKIP_CALL: &str = "fn noisy(a: *i64, n: i64) {\n\
    var i: i64 = 0\n\
    while i < n {\n\
        a[i] = i\n\
        print_i64(i)\n\
        i += 1\n\
    }\n\
    }\n\
    fn main() {\n\
        var a: [4]i64 = [0,0,0,0]\n\
        noisy((&mut a) as *i64, 4)\n\
    }\n";

const SKIP_STRIDE: &str = "fn fill(a: *i64, n: i64) {\n\
    var i: i64 = 0\n\
    while i < n {\n\
        a[i] = 7\n\
        i += 2\n\
    }\n\
    }\n\
    fn main() {\n\
        var a: [8]i64 = [0,0,0,0,0,0,0,0]\n\
        fill((&mut a) as *i64, 8)\n\
    }\n";

const SKIP_SCALAR: &str = "fn scan(a: *i64, n: i64) -> i64 {\n\
    var i: i64 = 0\n\
    var last: i64 = 0\n\
    while i < n {\n\
        last = a[i] + 1\n\
        i += 1\n\
    }\n\
    return last\n\
    }\n\
    fn main() {\n\
        var a: [4]i64 = [1,2,3,4]\n\
        print_i64(scan((&mut a) as *i64, 4))\n\
    }\n";

#[test]
fn vectorizes_runtime_length_pointer_loop() {
    let mut program = lower_raw(POINTER_ADD);
    reset_opt_report();
    crate::optimize_program(&mut program);
    let report = take_opt_report();
    let applied = report
        .passes
        .get("vectorize")
        .map_or(0, |stats| stats.applied);
    assert!(applied >= 1, "vectorize applied {applied}");
    assert!(program.functions.iter().any(has_wide_vector));
    assert!(program.functions.iter().any(has_wide_copy));
    assert!(crate::verify_program(&program, "test.bplus").is_ok());
}

#[test]
fn vectorizes_slice_reduction_with_vector_body() {
    let stats = strict_vectorize_stats(SLICE_SUM);
    assert!(
        stats.applied >= 1,
        "applied={} skipped={} failures={} skip={:?} failure={:?}",
        stats.applied,
        stats.skipped,
        stats.failures,
        stats.skip_reasons,
        stats.failure_reasons
    );
    assert_eq!(stats.skipped, 0, "skip reasons {:?}", stats.skip_reasons);
}

#[test]
fn reports_call_unknown_stride_and_scalar_varying_skips() {
    let call = vectorize_stats(SKIP_CALL);
    assert_eq!(call.applied, 0);
    assert!(call.skipped >= 1);
    assert!(call.skip_reasons.get("Call").map_or(0, |count| *count) >= 1);
    let stride = vectorize_stats(SKIP_STRIDE);
    assert_eq!(stride.applied, 0);
    assert!(stride.skipped >= 1);
    assert!(
        stride
            .skip_reasons
            .get("unknown_stride")
            .map_or(0, |count| *count)
            >= 1
    );
    let scalar = vectorize_stats(SKIP_SCALAR);
    assert_eq!(scalar.applied, 0);
    assert!(scalar.skipped >= 1);
    assert!(
        scalar
            .skip_reasons
            .get("scalar_varying")
            .map_or(0, |count| *count)
            >= 1
    );
}
