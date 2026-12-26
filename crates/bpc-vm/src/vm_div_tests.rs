use crate::vm_test_support::{lower_source, run};

#[test]
fn evaluates_i64_min_division_and_remainder() {
    let output = run("fn main() {\n\
         let m: i64 = -9223372036854775807 - 1\n\
         print_i64(m / -1)\n\
         print_i64(m % -1)\n\
         print_i64(m / 2)\n\
         print_i64(m % 2)\n\
         print_i64((-7) / 2)\n\
         print_i64((-7) % 2)\n\
         print_i64(7 / (-2))\n\
         print_i64(7 % (-2))\n\
         }\n");
    assert_eq!(
        output,
        "-9223372036854775808\n0\n-4611686018427387904\n0\n-3\n-1\n-3\n1\n"
    );
}

#[test]
fn evaluates_unsigned_division_shift_and_comparison() {
    let output = run("fn unsigned_ops(x: u64) -> u64 {\n\
         let part: u64 = x / 1000\n\
         let rem: u64 = x % 1000\n\
         let shifted: u64 = x >> 63\n\
         let flag: u64 = if x >= 18446744073709551615 { 1 as u64 } else { 0 as u64 }\n\
         return part + rem + shifted + flag\n\
         }\n\
         fn main() {\n\
         print_i64(unsigned_ops(18446744073709551615) as i64)\n\
         print_i64(unsigned_ops(9223372036854775808) as i64)\n\
         let small: u64 = 1000\n\
         print_i64((small / 10) as i64)\n\
         print_i64((small % 7) as i64)\n\
         }\n");
    assert_eq!(output, "18446744073710168\n9223372036855584\n100\n6\n");
}

#[test]
fn rejects_runtime_zero_divisor_and_remainder() {
    for operator in ["/", "%"] {
        let source = format!(
            "fn main() {{ let a: i64 = read_i64() let b: i64 = read_i64() print_i64(a {operator} b) }}"
        );
        let mir = lower_source(&source, "test.bplus");
        let error = match crate::run_program_with_input(&mir, b"10\n0\n") {
            Ok(_) => String::new(),
            Err(error) => error.to_string(),
        };
        assert!(error.contains("division by zero"), "{error}");
    }
}

#[test]
fn prints_i64_min_and_converts_to_string() {
    let output = run("fn main() {\n\
         let m: i64 = -9223372036854775807 - 1\n\
         print_i64(m)\n\
         let text: string = i64_to_string(m)\n\
         print(text)\n\
         print_i64(strlen(text))\n\
         }\n");
    assert_eq!(output, "-9223372036854775808\n-9223372036854775808\n20\n");
}
