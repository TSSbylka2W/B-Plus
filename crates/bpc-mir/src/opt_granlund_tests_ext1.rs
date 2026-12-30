use super::*;
#[test]
pub fn granlund_pass_directly_rewrites_signed_and_unsigned() {
    let source = "fn signed_calc(x: i64) -> i64 { return x / 1000000 }\n\
        fn unsigned_calc(x: u64) -> u64 { return x / 7 }\n\
        fn main() { print_i64(signed_calc(123456789)) }\n";
    let mut program = lower_raw(source);
    let signed = program
        .functions
        .iter_mut()
        .find(|item| item.name == "signed_calc");
    let Some(signed) = signed else {
        panic!("missing signed_calc");
    };
    assert!(
        reduce_granlund(signed),
        "signed rewrite failed: {signed:#?}"
    );
    let unsigned = program
        .functions
        .iter_mut()
        .find(|item| item.name == "unsigned_calc");
    assert!(unsigned.is_some_and(reduce_granlund));
    if let Err(error) = crate::verify_program(&program, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    let signed = function(&program, "signed_calc");
    let unsigned = function(&program, "unsigned_calc");
    assert_no_divrem(signed);
    assert_no_divrem(unsigned);
    assert_eq!(
        run_function(signed, 123_456_789_u64),
        Some((123_i64.cast_unsigned(), 0))
    );
    assert_eq!(run_function(unsigned, u64::MAX), Some((u64::MAX / 7, 0)));
}
