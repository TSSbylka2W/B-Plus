use crate::ir::MirTerminator;
use crate::opt_lattice::{Congruence, Fact, KnownBits};
use crate::opt_lattice_ops::binary_fact;
use crate::opt_stage5_tests::{function, optimized};
use bpc_parser::ast::BinaryOp;

fn branch_count(function: &crate::MirFunction) -> usize {
    function
        .blocks
        .iter()
        .filter(|block| matches!(block.terminator, Some(MirTerminator::Branch { .. })))
        .count()
}

#[test]
fn congruence_join_meet_and_scale() {
    let first = Congruence::new(4, 1);
    let second = Congruence::new(6, 3);
    assert_eq!(first.join(second), Congruence::new(2, 1));
    assert_eq!(first.meet(second), Some(second));
    assert!(first.contradicts(Congruence::new(6, 0)));
    assert_eq!(first.scale(-3), Congruence::new(12, 9));
    assert_eq!(Congruence::new(2, 1).scale(-3), Congruence::new(6, 3));
    assert_eq!(first.scale(2), Congruence::new(8, 2));
}

#[test]
fn known_bits_transfer_tracks_shifts_and_masks() {
    let unknown = Fact::top();
    let shifted = binary_fact(BinaryOp::ShiftLeft, unknown, Fact::constant_bits(4), false);
    assert_eq!(shifted.bits.zeros & 0b1111, 0b1111);
    let masked = binary_fact(BinaryOp::BitAnd, unknown, Fact::constant_bits(7), false);
    assert_eq!(masked.bits.zeros | masked.bits.ones, !7_u64);
    let odd = binary_fact(BinaryOp::BitOr, unknown, Fact::constant_bits(1), false);
    assert_eq!(odd.truth(), Some(true));
    let multiply = binary_fact(BinaryOp::Multiply, unknown, Fact::constant_bits(4), false);
    assert_eq!(multiply.congruence, Congruence::new(4, 0));
}

#[test]
fn known_bits_add_propagates_through_uniform_carry() {
    let low_zero = KnownBits { zeros: 1, ones: 0 };
    let fact = Fact {
        range: crate::opt_range::Range::top(),
        congruence: Congruence::top(),
        bits: low_zero,
    };
    let sum = binary_fact(BinaryOp::Add, fact, Fact::constant_bits(1), false);
    assert_eq!(sum.bits.ones & 1, 1);
    assert_eq!(sum.truth(), Some(true));
}

#[test]
fn folds_branch_rejected_by_known_bits() {
    let program = optimized(
        "fn masked(x: i64) -> i64 {\n\
        let y: i64 = x & 3\n\
        if y == 4 { return 1 }\n\
        return 2\n\
        }\n\
        fn main() { print_i64(masked(1)) }",
    );
    assert_eq!(branch_count(function(&program, "masked")), 0);
}

#[test]
fn folds_branch_rejected_by_shift_known_bits() {
    let program = optimized(
        "fn shift(x: i64) -> i64 {\n\
        let y: i64 = x << 4\n\
        if y == 8 { return 1 }\n\
        return 2\n\
        }\n\
        fn main() { print_i64(shift(1)) }",
    );
    assert_eq!(branch_count(function(&program, "shift")), 0);
}

#[test]
fn folds_branch_rejected_by_congruence() {
    let program = optimized(
        "fn parity(x: i64, y: i64) -> i64 {\n\
        let a: i64 = x * 4\n\
        let b: i64 = y * 2 + 1\n\
        if a == b { return 1 }\n\
        return 2\n\
        }\n\
        fn main() { print_i64(parity(1, 1)) }",
    );
    assert_eq!(branch_count(function(&program, "parity")), 0);
}

#[test]
fn folds_branch_from_nonzero_mask() {
    let program = optimized(
        "fn nonzero(x: i64) -> i64 {\n\
        if (x | 1) == 0 { return 1 }\n\
        return 2\n\
        }\n\
        fn main() { print_i64(nonzero(0)) }",
    );
    assert_eq!(branch_count(function(&program, "nonzero")), 0);
}
