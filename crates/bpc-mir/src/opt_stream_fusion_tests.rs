use crate::ir::{MirFunction, MirTerminator};
use crate::opt_stage5_tests::{function, optimized};

fn loop_count(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .enumerate()
        .filter(|(index, block)| {
            matches!(
                block.terminator.as_ref(),
                Some(MirTerminator::Goto(target)) if target.index() <= *index
            )
        })
        .count()
}

const INDEPENDENT_THREE_LOOPS: &str = "fn fuse_three(n: i64) -> i64 {\n\
    var xs: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
    var ys: [8]i64 = [0, 0, 0, 0, 0, 0, 0, 0]\n\
    var zs: [8]i64 = [0, 0, 0, 0, 0, 0, 0, 0]\n\
    for i in 0..n { ys[i] = xs[i] * 2 }\n\
    for j in 0..n { zs[j] = xs[j] + 1 }\n\
    var acc: i64 = 0\n\
    for k in 0..n { acc = acc + ys[k] + zs[k] }\n\
    return acc\n\
    }\n\
    fn main() { print_i64(fuse_three(8)) }\n";

#[test]
fn fuses_adjacent_counted_loops() {
    let program = optimized(INDEPENDENT_THREE_LOOPS);
    let fused = function(&program, "fuse_three");
    assert_eq!(loop_count(fused), 1);
}

#[test]
fn fuses_loops_with_symbolic_start_and_bound() {
    let source = "fn fuse_symbolic(s: i64, n: i64) -> i64 {\n\
        var xs: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
        var ys: [8]i64 = [0, 0, 0, 0, 0, 0, 0, 0]\n\
        var zs: [8]i64 = [0, 0, 0, 0, 0, 0, 0, 0]\n\
        for i in s..n { ys[i] = xs[i] * 2 }\n\
        for j in s..n { zs[j] = xs[j] + 1 }\n\
        return ys[0] + zs[0]\n\
        }\n\
        fn main() { print_i64(fuse_symbolic(0, 8)) }\n";
    let program = optimized(source);
    let fused = function(&program, "fuse_symbolic");
    assert_eq!(loop_count(fused), 1);
}

#[test]
fn keeps_loops_when_second_reads_first_scalar_definition() {
    let source = "fn dependent(n: i64) -> i64 {\n\
        var xs: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
        var zs: [8]i64 = [0, 0, 0, 0, 0, 0, 0, 0]\n\
        var t: i64 = 0\n\
        for i in 0..n { t = xs[i] * 2 }\n\
        for j in 0..n { zs[j] = t + 1 }\n\
        return zs[0] + t\n\
        }\n\
        fn main() { print_i64(dependent(8)) }\n";
    let program = optimized(source);
    let kept = function(&program, "dependent");
    assert_eq!(loop_count(kept), 2);
}

#[test]
fn keeps_loops_with_different_bounds() {
    let source = "fn mismatch(n: i64, m: i64) -> i64 {\n\
        var xs: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
        var ys: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
        for i in 0..n { xs[i] = xs[i] * 2 }\n\
        for j in 0..m { ys[j] = ys[j] + 1 }\n\
        return xs[0] + ys[0]\n\
        }\n\
        fn main() { print_i64(mismatch(4, 4)) }\n";
    let program = optimized(source);
    let kept = function(&program, "mismatch");
    assert_eq!(loop_count(kept), 2);
}

#[test]
fn keeps_loops_with_different_comparison() {
    let source = "fn bounds(n: i64) -> i64 {\n\
        var xs: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
        var ys: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
        for i in 0..n { xs[i] = xs[i] * 2 }\n\
        for j in 0..=n { ys[j] = ys[j] + 1 }\n\
        return xs[0] + ys[0]\n\
        }\n\
        fn main() { print_i64(bounds(4)) }\n";
    let program = optimized(source);
    let kept = function(&program, "bounds");
    assert_eq!(loop_count(kept), 2);
}

#[test]
fn keeps_loops_when_body_has_call() {
    let source = "fn side(n: i64) -> i64 {\n\
        var xs: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
        var ys: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
        for i in 0..n { xs[i] = xs[i] * 2 }\n\
        for j in 0..n { print_i64(ys[j]) }\n\
        return xs[0]\n\
        }\n\
        fn main() { print_i64(side(2)) }\n";
    let program = optimized(source);
    let kept = function(&program, "side");
    assert_eq!(loop_count(kept), 2);
}
