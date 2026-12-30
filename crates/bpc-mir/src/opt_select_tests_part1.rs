use super::*;
#[test]
pub fn guarded_bitand_division_becomes_shift() {
    let source = "fn choose(x: i64) -> i64 {\n\
        var result: i64 = 0\n\
        if (x & 3) == 0 { result = x / 4 } else { result = x + 1 }\n\
        return result\n\
        }\n\
        fn main() { print_i64(choose(8)) }\n";
    let program = optimized(source);
    let choose = function(&program, "choose");
    assert!(!has_binary(choose, BinaryOp::Divide));
    assert!(has_binary(choose, BinaryOp::ShiftRight));
}

#[test]
pub fn guarded_division_with_larger_divisor_is_kept() {
    let source = "fn choose(x: i64) -> i64 {\n\
        var result: i64 = x + 1\n\
        if x % 2 == 0 { result = x / 4 }\n\
        return result\n\
        }\n\
        fn main() { print_i64(choose(8)) }\n";
    let program = optimized(source);
    let choose = function(&program, "choose");
    assert!(has_binary(choose, BinaryOp::Divide));
}

#[test]
pub fn unguarded_division_is_kept() {
    let source = "fn half(x: i64) -> i64 { return x / 2 }\n\
        fn main() { print_i64(half(9)) }\n";
    let program = optimized(source);
    let half = function(&program, "half");
    assert!(has_binary(half, BinaryOp::Divide));
}

pub fn binary_count(function: &MirFunction, op: BinaryOp) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| matches!(instr, MirInstr::Binary { op: other, .. } if *other == op))
        .count()
}

#[test]
pub fn reduces_product_remainder_when_product_cannot_overflow() {
    let source = "fn main() {\n\
        let n: i64 = 20000000\n\
        var i: i64 = 1\n\
        var sum: i64 = 0\n\
        while i <= n {\n\
            sum += (i * i) % 97\n\
            i += 1\n\
        }\n\
        print_i64(sum)\n\
        }\n";
    let program = optimized(source);
    let main = function(&program, "main");
    assert_eq!(binary_count(main, BinaryOp::Remainder), 2);
    assert!(has_binary(main, BinaryOp::Multiply));
}

#[test]
pub fn keeps_product_remainder_when_product_may_overflow() {
    let source = "fn main() {\n\
        let x: i64 = read_i64()\n\
        print_i64((x * x) % 97)\n\
        }\n";
    let program = optimized(source);
    let main = function(&program, "main");
    assert_eq!(binary_count(main, BinaryOp::Remainder), 1);
    assert!(has_binary(main, BinaryOp::Multiply));
}
