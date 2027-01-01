use crate::opt_stage5_tests::lower_raw;
use crate::{SymbolicOutcome, prove_equivalent};

fn target(source: &str) -> crate::ir::MirFunction {
    let program = lower_raw(source);
    let Some(function) = program.functions.iter().find(|item| item.name == "f") else {
        panic!("missing f")
    };
    function.clone()
}

#[test]
fn symbolic_proves_identical_add() {
    let source = "fn f(x: i64) -> i64 { return x + 1 }";
    let function = target(source);
    assert_eq!(
        prove_equivalent(&function, &function),
        SymbolicOutcome::Proved
    );
}

#[test]
fn symbolic_finds_exact_signed_shift_counterexample() {
    let before = target("fn f(x: i64) -> i64 { return x / 2 }");
    let after = target("fn f(x: i64) -> i64 { return x >> 1 }");
    let SymbolicOutcome::Counterexample(inputs) = prove_equivalent(&before, &after) else {
        panic!("expected counterexample")
    };
    assert_eq!(inputs.len(), 1);
    let value = inputs[0].cast_signed();
    let expected = value / 2;
    let actual = value >> 1;
    assert_ne!(expected, actual);
}

#[test]
fn symbolic_finds_branch_counterexample() {
    let before = target("fn f(x: i64) -> i64 { if x > 0 { return 10 } else { return 20 } }");
    let after = target("fn f(x: i64) -> i64 { if x > 0 { return 10 } else { return 21 } }");
    let SymbolicOutcome::Counterexample(inputs) = prove_equivalent(&before, &after) else {
        panic!("expected counterexample")
    };
    assert_eq!(inputs.len(), 1);
    assert!(inputs[0].cast_signed() <= 0);
}

#[test]
fn symbolic_guards_are_path_conditioned() {
    let before = target("fn f(x: i64) -> i64 { if x == 0 { return 7 } else { return 100 / x } }");
    let after = target("fn f(x: i64) -> i64 { if x == 0 { return 8 } else { return 100 / x } }");
    let SymbolicOutcome::Counterexample(inputs) = prove_equivalent(&before, &after) else {
        panic!("expected counterexample")
    };
    assert_eq!(inputs, vec![0]);
}

#[test]
fn symbolic_proves_unsigned_shift_equivalence() {
    let before = target("fn f(x: u64) -> u64 { return x / 2 }");
    let after = target("fn f(x: u64) -> u64 { return x >> 1 }");
    assert_eq!(prove_equivalent(&before, &after), SymbolicOutcome::Proved);
}

#[test]
fn symbolic_handles_constant_loop() {
    let source =
        "fn f() -> i64 { var i: i64 = 0 var s: i64 = 0 while i < 8 { s += i i += 1 } return s }";
    let before = target(source);
    let after = target(source);
    assert_eq!(prove_equivalent(&before, &after), SymbolicOutcome::Proved);
}

#[test]
fn symbolic_canonicalizes_identity_terms() {
    let xor_self = target("fn f(x: i64) -> i64 { return x ^ x }");
    let zero = target("fn f(x: i64) -> i64 { return 0 }");
    assert_eq!(prove_equivalent(&xor_self, &zero), SymbolicOutcome::Proved);
    let add_zero = target("fn f(x: i64) -> i64 { return x + 0 }");
    let identity = target("fn f(x: i64) -> i64 { return x }");
    assert_eq!(
        prove_equivalent(&add_zero, &identity),
        SymbolicOutcome::Proved
    );
    let mul_one = target("fn f(x: i64) -> i64 { return x * 1 }");
    assert_eq!(
        prove_equivalent(&mul_one, &identity),
        SymbolicOutcome::Proved
    );
    let bit_zero = target("fn f(x: i64) -> i64 { return x & 0 }");
    assert_eq!(prove_equivalent(&bit_zero, &zero), SymbolicOutcome::Proved);
}

#[test]
fn symbolic_euf_proves_mul_commutativity() {
    let left = target("fn f(x: i64, y: i64) -> i64 { return x * y }");
    let right = target("fn f(x: i64, y: i64) -> i64 { return y * x }");
    assert_eq!(prove_equivalent(&left, &right), SymbolicOutcome::Proved);
}

#[test]
fn symbolic_proves_mul_shift_identity() {
    let left = target("fn f(x: i64) -> i64 { return x * 2 }");
    let right = target("fn f(x: i64) -> i64 { return x << 1 }");
    assert_eq!(prove_equivalent(&left, &right), SymbolicOutcome::Proved);
}

#[test]
fn symbolic_reduced_width_arena_refutes_identity() {
    use crate::prove_bv_equal;
    use crate::symbolic::Arena;
    let mut arena = Arena::for_width(8);
    let x = arena.bv_var();
    let zero = arena.bv_const_width(0);
    let masked = arena.bv_and(&x, &zero);
    assert_eq!(
        prove_bv_equal(&mut arena, &masked, &zero),
        SymbolicOutcome::Proved
    );
    let one = arena.bv_const_width(1);
    let low = arena.bv_and(&x, &one);
    assert!(matches!(
        prove_bv_equal(&mut arena, &x, &low),
        SymbolicOutcome::Counterexample(_)
    ));
}
