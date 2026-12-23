use crate::ir::{MirFunction, MirInstr};
use crate::opt_fuzz_tests::execute;
use crate::opt_stage5_tests::{function, lower_raw, optimized};

const POINTS: &str = r"struct Point {
    x: i64
    y: i64
    z: i64
}

fn work(n: i64) -> i64 {
    if n < 0 || n > 4 { return 0 }
    var pts: [4]Point = [Point { x: 0, y: 0, z: 0 }; 4]
    var i: i64 = 0
    while i < n {
        pts[i].x = i * 10
        pts[i].y = i * 20
        pts[i].z = i * 30
        i += 1
    }
    var acc: i64 = 0
    var j: i64 = 0
    while j < n {
        acc = acc + pts[j].x + pts[j].y * 2 + pts[j].z * 3
        j += 1
    }
    return acc + pts[2].x + pts[1].z
}

fn main() {
    print_i64(work(4))
}
";

const ESCAPED: &str = r"struct Point {
    x: i64
    y: i64
    z: i64
}

fn work(n: i64) -> i64 {
    var pts: [4]Point = [Point { x: 0, y: 0, z: 0 }; 4]
    var i: i64 = 0
    while i < n {
        pts[i].x = i * 10
        pts[i].y = i * 20
        pts[i].z = i * 30
        i += 1
    }
    let leaked: i64 = (&mut pts[0]) as i64
    return leaked - leaked + pts[0].x
}

fn main() {
    print_i64(work(4))
}
";

const NONZERO: &str = r"struct Point {
    x: i64
    y: i64
    z: i64
}

fn work(n: i64) -> i64 {
    var pts: [4]Point = [Point { x: 7, y: 8, z: 9 }; 4]
    var i: i64 = 0
    while i < n {
        pts[i].x = i * 10
        pts[i].y = i * 20
        pts[i].z = i * 30
        i += 1
    }
    return pts[0].x + pts[1].y + pts[2].z
}

fn main() {
    print_i64(work(4))
}
";

fn has_scale(function: &MirFunction, scale: u32) -> bool {
    function.blocks.iter().any(|block| {
        block
            .instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::Index { scale: other, .. } if *other == scale))
    })
}

fn has_offset(function: &MirFunction, bytes: i64) -> bool {
    function.blocks.iter().any(|block| {
        block
            .instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::Offset { bytes: other, .. } if *other == bytes))
    })
}

fn count_instrs(function: &MirFunction) -> usize {
    function.blocks.iter().map(|block| block.instrs.len()).sum()
}

#[test]
fn soa_layout_rewrites_point_arrays_and_preserves_results() {
    let raw = lower_raw(POINTS);
    let before = function(&raw, "work").clone();
    assert!(has_scale(&before, 24));
    let program = optimized(POINTS);
    let after = function(&program, "work");
    assert!(has_scale(after, 8));
    assert!(!has_scale(after, 24));
    assert!(has_offset(after, 32));
    assert!(has_offset(after, 64));
    assert!(has_offset(after, 72));
    for input in 0..=4 {
        let expected = execute(&before, input).map(|pair| pair.0);
        let actual = execute(after, input).map(|pair| pair.0);
        assert_eq!(actual, expected, "input {input}");
    }
}

#[test]
fn soa_layout_rejects_escaped_slot_addresses() {
    let raw = lower_raw(ESCAPED);
    let mut work = function(&raw, "work").clone();
    assert!(has_scale(&work, 24));
    let changed = crate::opt_soa_layout::optimize_soa_layout(&mut work);
    assert!(!changed);
    assert!(has_scale(&work, 24));
    assert!(!has_scale(&work, 8));
}

#[test]
fn soa_layout_rejects_nonzero_initialized_slot() {
    let raw = lower_raw(NONZERO);
    let mut work = function(&raw, "work").clone();
    assert!(has_scale(&work, 24));
    let changed = crate::opt_soa_layout::optimize_soa_layout(&mut work);
    assert!(!changed);
    assert!(has_scale(&work, 24));
    assert!(!has_scale(&work, 8));
    assert!(count_instrs(&work) > 0);
}
