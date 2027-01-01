use crate::opt_options::OptimizeOptions;
use crate::opt_stage5_tests::lower_raw;

const SOURCE: &str = "fn sum_xor(n: i64[0..100]) -> i64 {\n    var acc: i64 = 0\n    var i: i64 = 0\n    while i < n {\n        acc = acc ^ (i * 3)\n        i += 1\n    }\n    return acc\n}\n\nfn main() {\n    print_i64(sum_xor(17))\n}\n";

#[test]
fn unrolls_pure_accumulator_loop() {
    let mut program = lower_raw(SOURCE);
    crate::optimize_program(&mut program);
    assert!(crate::verify_program(&program, "test.bplus").is_ok());
    let changed: usize = program
        .functions
        .iter_mut()
        .map(crate::opt_unroll::unroll_reductions)
        .sum();
    assert!(changed > 0);
    assert!(crate::verify_program(&program, "test.bplus").is_ok());
    let mut forced = lower_raw(SOURCE);
    let options = OptimizeOptions {
        flags: OptimizeOptions::FORCE_UNROLL | OptimizeOptions::VECTORIZE_SECOND,
        ..OptimizeOptions::default()
    };
    crate::optimize_program_with_options(&mut forced, &options);
    assert!(crate::verify_program(&forced, "test.bplus").is_ok());
}
