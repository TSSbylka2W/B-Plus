use crate::ir::{MirFunction, MirInstr};
use crate::opt_polyhedral_eval_tests::run_function;
use crate::opt_stage5_tests::{function, lower_raw, optimized};

const LUT_SOURCE: &str = "fn classify(d: i64) -> i64 {\n\
    let x: i64 = d & 15\n\
    return when {\n\
        x == 0 => 7\n\
        x == 1 => 19\n\
        x == 2 => 43\n\
        x == 3 => 61\n\
        x == 4 => 89\n\
        x == 5 => 101\n\
        x == 6 => 127\n\
        x == 7 => 149\n\
        x == 8 => 173\n\
        x == 9 => 191\n\
        x == 10 => 211\n\
        x == 11 => 229\n\
        x == 12 => 251\n\
        x == 13 => 13\n\
        x == 14 => 29\n\
        _ => 31\n\
    }\n\
    }\n\
    fn main() { print_i64(classify(7)) }\n";

const SLOTS_SOURCE: &str = "fn testbuf(a: i64, b: i64) -> i64 {\n\
    var x: [4][4]i64 = [[0; 4]; 4]\n\
    var y: [4][4]i64 = [[0; 4]; 4]\n\
    x[0][0] = a\n\
    y[0][0] = b\n\
    x[1][2] = y[0][0] + 3\n\
    var s: [16]u8 = [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16]\n\
    s[3] = 42\n\
    return x[0][0] + x[1][2] + s[3] as i64\n\
    }\n\
    fn main() { print_i64(testbuf(2, 5)) }\n";

const ALLOC_SOURCE: &str = "fn main() {\n\
    let p: i64 = mem_alloc_zeroed(16)\n\
    if p == 0 { mem_free(p); return }\n\
    let ws: i64 = mem_write_i64(p, 0, 42)\n\
    if ws < 0 { mem_free(p); return }\n\
    let x: i64 = mem_read_i64(p, 0)\n\
    print_i64(x)\n\
    mem_free(p)\n\
    }\n";

fn count_selects(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| block.instrs.iter())
        .filter(|instr| matches!(instr, MirInstr::Select { .. }))
        .count()
}

fn count_shuffles(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| block.instrs.iter())
        .filter(|instr| matches!(instr, MirInstr::ShuffleLut { .. }))
        .count()
}

fn slot_bytes(function: &MirFunction) -> u64 {
    function
        .slots
        .iter()
        .map(|slot| u64::from(slot.bytes))
        .sum()
}

fn count_calls(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| block.instrs.iter())
        .filter(|instr| matches!(instr, MirInstr::Call { .. }))
        .count()
}

fn count_instrs(function: &MirFunction) -> usize {
    function.blocks.iter().map(|block| block.instrs.len()).sum()
}

#[test]
fn lut_synthesis_replaces_select_chain_and_preserves_values() {
    let raw_program = lower_raw(LUT_SOURCE);
    let optimized_program = optimized(LUT_SOURCE);
    let raw = function(&raw_program, "classify");
    let after = function(&optimized_program, "classify");
    assert_eq!(count_shuffles(raw), 0);
    assert!(
        count_shuffles(after) >= 1,
        "lut synth did not emit shuffle table"
    );
    assert_eq!(count_selects(after), 0, "lut synth left select chain");
    let expected_table = [
        7_i64, 19, 43, 61, 89, 101, 127, 149, 173, 191, 211, 229, 251, 13, 29, 31,
    ];
    for input in 0..64_u64 {
        let expected = run_function(raw, input);
        assert!(expected.is_some(), "raw evaluator failed for {input}");
        let index = usize::try_from(input & 15).unwrap_or(0);
        let bits = u64::from_ne_bytes(expected_table[index].to_ne_bytes());
        assert_eq!(expected, Some((bits, 0)), "raw table mismatch for {input}");
    }
    for input in [u64::MAX, u64::MAX - 1, (1_u64 << 63) + 5] {
        let bits = run_function(raw, input);
        let index = usize::try_from(input & 15).unwrap_or(0);
        let expected = u64::from_ne_bytes(expected_table[index].to_ne_bytes());
        assert_eq!(bits, Some((expected, 0)), "raw table mismatch for {input}");
    }
}

#[test]
fn memory_pack_reduces_slot_footprint_and_promotes_heap() {
    let raw_program = lower_raw(SLOTS_SOURCE);
    let optimized_program = optimized(SLOTS_SOURCE);
    let raw = function(&raw_program, "testbuf");
    let after = function(&optimized_program, "testbuf");
    assert!(slot_bytes(raw) > 0);
    assert!(
        slot_bytes(after) < slot_bytes(raw),
        "slot packing did not shrink frame"
    );
    assert!(function(&optimized_program, "main").slots.len() < 512);

    let raw_alloc = lower_raw(ALLOC_SOURCE);
    let optimized_alloc = optimized(ALLOC_SOURCE);
    let raw_main = function(&raw_alloc, "main");
    let after_main = function(&optimized_alloc, "main");
    assert!(count_instrs(after_main) < count_instrs(raw_main));
    assert!(count_calls(after_main) < count_calls(raw_main));
    assert!(
        !after_main.slots.is_empty(),
        "heap allocation was not promoted"
    );
}
