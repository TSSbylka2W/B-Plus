mod support;
use support::{bpc, check_case, temp_dir};

#[test]
fn vm_native_and_llvm_agree_on_arithmetic_calls_and_state() {
    let cases = [
        (
            "stack_args",
            "struct SumTerms { first_term: i64, second_term: i64, third_term: i64, fourth_term: i64, fifth_term: i64, sixth_term: i64, seventh_term: i64, eighth_term: i64, ninth_term: i64, tenth_term: i64 }\n\
             fn sum10(terms: &SumTerms) -> i64 {\n\
             return terms.first_term + terms.second_term * 2 + terms.third_term * 3 + terms.fourth_term * 4 + terms.fifth_term * 5 + terms.sixth_term * 6 + terms.seventh_term * 7 + terms.eighth_term * 8 + terms.ninth_term * 9 + terms.tenth_term * 10\n\
             }\n\
             fn main() {\n\
             let first_terms: SumTerms = SumTerms { first_term: 1, second_term: 2, third_term: 3, fourth_term: 4, fifth_term: 5, sixth_term: 6, seventh_term: 7, eighth_term: 8, ninth_term: 9, tenth_term: 10 }\n\
             print_i64(sum10(&first_terms))\n\
             let x: i64 = 11\n\
             let second_terms: SumTerms = SumTerms { first_term: x, second_term: x + 1, third_term: x + 2, fourth_term: x + 3, fifth_term: x + 4, sixth_term: x + 5, seventh_term: x + 6, eighth_term: x + 7, ninth_term: x + 8, tenth_term: x + 9 }\n\
             print_i64(sum10(&second_terms))\n\
             }\n",
        ),
        (
            "spills_and_divisions",
            "const LOOP_END: i64 = 5\n\
             fn mix(left: i64, right: i64) -> i64 {\n\
             let product_sum: i64 = (left + right) * (left - right) + (left * right) / 3\n\
             let quotient: i64 = (-left) / 7 + (-right) % 5\n\
             let weighted: i64 = left * 13 + right * 17 + product_sum * 3 + quotient * 11\n\
             let combined: i64 = (weighted + left * 2 + right * 4) * (product_sum - quotient) + weighted / 9\n\
             return combined\n\
             }\n\
             fn main() {\n\
             var total: i64 = 0\n\
             var i: i64 = -5\n\
             while i <= LOOP_END {\n\
             total += mix(i * 7, i * 11 + 3)\n\
             i += 1\n\
             }\n\
             print_i64(total)\n\
             print_i64((-7) / 2)\n\
             print_i64((-7) % 2)\n\
             }\n",
        ),
        (
            "arrays_and_pointers",
            "const ARRAY_LENGTH: i64 = 6\n\
             fn bump(buffer: *i64, delta: i64) {\n\
             *buffer = *buffer + delta\n\
             }\n\
             fn main() {\n\
             var values: [6]i64 = [3, 1, 4, 1, 5, 9]\n\
             var accumulated: i64 = 0\n\
             var i: i64 = 0\n\
             while i < ARRAY_LENGTH {\n\
             bump((&mut values[i]) as *i64, i * 2)\n\
             accumulated = accumulated * 3 + values[i]\n\
             i += 1\n\
             }\n\
             print_i64(accumulated)\n\
             }\n",
        ),
        (
            "when_select",
            "const CLASSIFY_END: i64 = 3\n\
             fn classify(x: i64) -> i64 { return when { x < 0 => -1, x == 0 => 0, _ => x * 2 } }\n\
             fn main() { var total: i64 = 0 var i: i64 = -3 while i <= CLASSIFY_END { total = total * 10 + classify(i) i += 1 } print_i64(total) }\n",
        ),
        (
            "plan_machine",
            "const TICK_BOUND: i64 = 3\n\
             state Idle {\n\
             var count: i64[0..16] = 0\n\
             entry { print(\"idle\\n\") }\n\
             on start -> Running { count = 0 }\n\
             }\n\
             state Running {\n\
             var count: i64[0..16] = 0\n\
             on tick [count < TICK_BOUND] -> Self {\n\
             print_i64(count)\n\
             count += 1\n\
             }\n\
             on stop -> Idle { }\n\
             }\n\
             fire start\n\
             fire tick\n\
             fire tick\n\
             fire tick\n\
             fire tick\n\
             fire stop\n\
             fn main() { print(\"done\\n\") }\n",
        ),
    ];
    for (name, source) in cases {
        check_case(name, source);
    }
}

const VECTOR_SOURCE: &str = include_str!("fixtures/vectors_hard.bplus");

#[test]
fn vm_native_and_llvm_agree_on_vectors() {
    check_case("vectors", VECTOR_SOURCE);
    let dir = temp_dir("vectors-ir");
    let path = dir.join("vectors.bplus");
    std::fs::write(&path, VECTOR_SOURCE).expect("write vector source");
    let ir = bpc()
        .args(["emit-llvm", &path.to_string_lossy()])
        .output()
        .expect("emit vector llvm ir");
    assert!(ir.status.success());
    let text = String::from_utf8_lossy(&ir.stdout);
    for marker in [
        "<16 x i8>",
        "<32 x i8>",
        "<16 x i16>",
        "<8 x i16>",
        "<4 x i32>",
        "<4 x i64>",
        "<2 x i64>",
        "add <32 x i8>",
        "sub <16 x i16>",
        "xor <4 x i32>",
        "and <8 x i16>",
        "or <4 x i64>",
        "xor <16 x i8>",
        "icmp eq <16 x i8>",
        "bitcast <16 x i1>",
        "icmp eq <32 x i8>",
    ] {
        assert!(text.contains(marker), "llvm ir missing `{marker}`");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

const SCANNER_SOURCE: &str = include_str!("fixtures/scanner_hard.bplus");

#[test]
fn vm_native_and_llvm_agree_on_scanner_builtins() {
    check_case("scanner", SCANNER_SOURCE);
    let dir = temp_dir("scanner-ir");
    let path = dir.join("scanner.bplus");
    std::fs::write(&path, SCANNER_SOURCE).expect("write scanner source");
    let ir = bpc()
        .args(["emit-llvm", &path.to_string_lossy()])
        .output()
        .expect("emit scanner llvm ir");
    assert!(ir.status.success());
    let text = String::from_utf8_lossy(&ir.stdout);
    for marker in [
        "icmp eq <16 x i8>",
        "icmp eq <32 x i8>",
        "bitcast <16 x i1>",
        "bitcast <32 x i1>",
        "llvm.x86.avx2.pshuf.b",
        "llvm.x86.ssse3.pshuf.b.128",
    ] {
        assert!(text.contains(marker), "llvm ir missing `{marker}`");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

const SCANNER_VECTOR_SOURCE: &str = include_str!("fixtures/scanner_vector_hard.bplus");

#[test]
fn scanner_methods_work_directly_on_vectors() {
    let output = check_case("scanner-vector", SCANNER_VECTOR_SOURCE);
    assert_eq!(
        output, "32805\n3\n3\n2147549184\n31\n15\n0\n",
        "unexpected vector scanner output"
    );
}

#[test]
fn struct_field_reordering_preserves_access() {
    let source = "struct Mixed { first_byte: u8, wide_word: i64, third_byte: u8, narrow_word: i32 }\n\
        fn main() {\n\
            let one = Mixed { first_byte: 1, wide_word: 2, third_byte: 3, narrow_word: 4 }\n\
            print_i64(sizeof(Mixed) as i64)\n\
            print_i64(one.first_byte as i64)\n\
            print_i64(one.wide_word)\n\
            print_i64(one.third_byte as i64)\n\
            print_i64(one.narrow_word as i64)\n\
            let many: [2]Mixed = [Mixed { first_byte: 5, wide_word: 6, third_byte: 7, narrow_word: 8 }, Mixed { first_byte: 9, wide_word: 10, third_byte: 11, narrow_word: 12 }]\n\
            print_i64(many[1].wide_word)\n\
            print_i64(many[0].narrow_word as i64)\n\
        }\n";
    let output = check_case("struct-reorder", source);
    assert_eq!(output, "16\n1\n2\n3\n4\n10\n8\n");
}
