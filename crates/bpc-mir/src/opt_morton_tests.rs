use crate::ir::{MirFunction, MirInstr};
use crate::opt_morton_bits::{linear_to_morton, spread2_swar, spread3_swar};
use crate::opt_stage5_tests::{function, lower_raw, optimized};

const MORTON_2D: &str = "fn main() {\n\
    var g: [64]i64 = [0; 64]\n\
    var y: i64 = 0\n\
    while y < 8 {\n\
        var x: i64 = 0\n\
        while x < 8 {\n\
            g[y * 8 + x] = y * 10 + x\n\
            x += 1\n\
        }\n\
        y += 1\n\
    }\n\
    var total: i64 = 0\n\
    y = 0\n\
    while y < 8 {\n\
        var x: i64 = 0\n\
        while x < 8 {\n\
            total += g[y * 8 + x]\n\
            x += 1\n\
        }\n\
        y += 1\n\
    }\n\
    print_i64(total)\n\
    }\n";

const MORTON_3D: &str = "fn main() {\n\
    var g: [512]i64 = [0; 512]\n\
    var z: i64 = 0\n\
    while z < 8 {\n\
        var y: i64 = 0\n\
        while y < 8 {\n\
            var x: i64 = 0\n\
            while x < 8 {\n\
                g[z * 64 + y * 8 + x] = z * 100 + y * 10 + x\n\
                x += 1\n\
            }\n\
            y += 1\n\
        }\n\
        z += 1\n\
    }\n\
    var total: i64 = 0\n\
    z = 0\n\
    while z < 8 {\n\
        var y: i64 = 0\n\
        while y < 8 {\n\
            var x: i64 = 0\n\
            while x < 8 {\n\
                total += g[z * 64 + y * 8 + x]\n\
                x += 1\n\
            }\n\
            y += 1\n\
        }\n\
        z += 1\n\
    }\n\
    print_i64(total)\n\
    }\n";

const MORTON_SMALL: &str = "fn main() {\n\
    var g: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
    var total: i64 = 0\n\
    var i: i64 = 0\n\
    while i < 8 {\n\
        total += g[i]\n\
        i += 1\n\
    }\n\
    print_i64(total)\n\
    }\n";

const MORTON_COPY: &str = "fn main() {\n\
    var a: [16]i64 = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]\n\
    var b: [16]i64 = [0; 16]\n\
    b = a\n\
    var total: i64 = 0\n\
    var y: i64 = 0\n\
    while y < 4 {\n\
        var x: i64 = 0\n\
        while x < 4 {\n\
            total += b[y * 4 + x]\n\
            x += 1\n\
        }\n\
        y += 1\n\
    }\n\
    print_i64(total)\n\
    }\n";

fn has_const(function: &MirFunction, value: u64) -> bool {
    function.blocks.iter().any(|block| {
        block.instrs.iter().any(|instr| {
            matches!(
                instr,
                MirInstr::Const {
                    value: crate::ir::MirConst::Int(bits),
                    ..
                } if *bits == value
            )
        })
    })
}

fn contains_any(program: &crate::ir::MirProgram, value: u64) -> bool {
    program
        .functions
        .iter()
        .any(|function| has_const(function, value))
}

#[test]
fn morton_spread_matches_bit_interleave() {
    for value in [0_u64, 1, 2, 3, 7, 255, 1023, 65535] {
        let mut expected2 = 0_u64;
        for bit in 0..32_u32 {
            if (value >> bit) & 1 != 0 {
                expected2 |= 1_u64 << (bit * 2);
            }
        }
        assert_eq!(spread2_swar(value), expected2);
        let mut expected3 = 0_u64;
        for bit in 0..21_u32 {
            if (value >> bit) & 1 != 0 {
                expected3 |= 1_u64 << (bit * 3);
            }
        }
        assert_eq!(spread3_swar(value), expected3);
    }
    let mut seen = std::collections::HashSet::new();
    for linear in 0..64_u64 {
        let morton = linear_to_morton(linear, 3, 2);
        assert!(morton < 64);
        assert!(seen.insert(morton), "duplicate morton code for {linear}");
    }
}

#[test]
fn morton_transforms_two_and_three_dimensional_slots() {
    let mask2 = 0x5555_5555_5555_5555_u64;
    let mask3 = 0x1249_2492_4924_9249_u64;
    let program2 = optimized(MORTON_2D);
    assert!(contains_any(&program2, mask2), "2D morton was not emitted");
    assert!(!contains_any(&optimized(MORTON_3D), mask2));
    assert!(
        contains_any(&optimized(MORTON_3D), mask3),
        "3D morton was not emitted"
    );
    let raw = lower_raw(MORTON_2D);
    assert!(!contains_any(&raw, mask2));
}

#[test]
fn morton_skips_small_and_unlinked_slots() {
    let mask2 = 0x5555_5555_5555_5555_u64;
    assert!(!contains_any(&optimized(MORTON_SMALL), mask2));
    let program = optimized(MORTON_COPY);
    let main = function(&program, "main");
    assert!(has_const(main, mask2));
}
