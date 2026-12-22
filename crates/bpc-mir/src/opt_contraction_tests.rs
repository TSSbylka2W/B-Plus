use crate::ir::{MirFunction, MirInstr};
use crate::opt_contraction::contract_arrays;
use crate::opt_contraction_addr::analyze;
use crate::opt_polyhedral_eval_tests::run_function;
use crate::opt_stage5_tests::{function, lower_raw, optimized};

const CONTRACT: &str = "fn work(n: i64) -> i64 {\n\
    var tmp: [8]i64 = [0; 8]\n\
    var out: [8]i64 = [0; 8]\n\
    for i in 0..n {\n\
        tmp[i] = i * 3 + 1\n\
        out[i] = tmp[i] + 2\n\
    }\n\
    return out[3] + out[6]\n\
    }\n\
    fn main() { print_i64(work(8)) }\n";

fn slot_accesses(function: &MirFunction, slot: crate::ids::MirSlotId) -> usize {
    let addrs = analyze(function);
    let mut count = 0;
    for block in &function.blocks {
        for instr in &block.instrs {
            let hits = match instr {
                MirInstr::Store { address, .. }
                | MirInstr::StoreBe { address, .. }
                | MirInstr::Zero { address, .. }
                | MirInstr::Load { address, .. }
                | MirInstr::LoadBe { address, .. } => {
                    addrs.get(address).is_some_and(|addr| addr.root == slot)
                }
                MirInstr::MemCopy { dest, source, .. } => [dest, source]
                    .iter()
                    .any(|reg| addrs.get(*reg).is_some_and(|addr| addr.root == slot)),
                _ => false,
            };
            count += usize::from(hits);
        }
    }
    count
}

#[test]
fn contraction_removes_temporary_array_accesses() {
    let mut program = lower_raw(CONTRACT);
    let work = program
        .functions
        .iter_mut()
        .find(|item| item.name == "work")
        .expect("work function");
    let index = work
        .slots
        .iter()
        .position(|slot| slot.bytes == 64)
        .expect("temporary slot");
    let slot = crate::ids::MirSlotId::new(index);
    let before = slot_accesses(work, slot);
    contract_arrays(work);
    assert!(before > 0);
    assert_eq!(slot_accesses(work, slot), 0);
}

#[test]
fn contraction_preserves_results_of_optimized_program() {
    let raw = lower_raw(CONTRACT);
    let optimized_program = optimized(CONTRACT);
    let raw_work = function(&raw, "work");
    let optimized_work = function(&optimized_program, "work");
    for input in 1..=8 {
        let expected = run_function(raw_work, input);
        assert!(expected.is_some());
        assert_eq!(run_function(optimized_work, input), expected);
    }
}

#[test]
fn contraction_preserves_slot_read_by_scan_eq() {
    let source = "fn work(n: i64) -> i64 {\n\
        var buf: [16]u8 = [0; 16]\n\
        var acc: i64 = 0\n\
        for i in 0..n {\n\
            let p: i64 = i & 15\n\
            buf[p] = (i % 251) as u8\n\
            let m: u32 = buf.scan_eq(34 as u8)\n\
            acc += (m as i64) + (buf[p] as i64)\n\
        }\n\
        return acc\n\
        }\n\
        fn main() { print_i64(work(8)) }\n";
    let mut program = lower_raw(source);
    let work = program
        .functions
        .iter_mut()
        .find(|item| item.name == "work")
        .expect("work function");
    let addrs = analyze(work);
    let slot = work
        .blocks
        .iter()
        .flat_map(|block| block.instrs.iter())
        .find_map(|instr| match instr {
            MirInstr::ScanEq { source, .. } => addrs.get(source).map(|addr| addr.root),
            _ => None,
        })
        .expect("scan slot");
    let before = slot_accesses(work, slot);
    contract_arrays(work);
    assert!(before > 0);
    assert_eq!(slot_accesses(work, slot), before);
}

#[test]
fn contraction_keeps_differently_indexed_reads() {
    let source = "fn work(n: i64) -> i64 {\n\
        var tmp: [8]i64 = [0; 8]\n\
        for i in 0..n {\n\
            tmp[i] = i + 1\n\
        }\n\
        var acc: i64 = 0\n\
        for j in 1..n {\n\
            tmp[j] = j + 1\n\
            acc = acc + tmp[j - 1]\n\
        }\n\
        return acc + tmp[3]\n\
        }\n\
        fn main() { print_i64(work(8)) }\n";
    let raw = lower_raw(source);
    let optimized_program = optimized(source);
    let raw_work = function(&raw, "work");
    let optimized_work = function(&optimized_program, "work");
    for input in 1..=8 {
        assert_eq!(
            run_function(optimized_work, input),
            run_function(raw_work, input)
        );
    }
}
