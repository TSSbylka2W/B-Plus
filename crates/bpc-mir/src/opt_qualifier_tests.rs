use crate::opt_stage5_tests::{function, optimized};

const QUALIFIED: &str = "struct Packet {\n\
    tag: u8\n\
    value: Aligned<32, i64>\n\
}\n\
fn work(n: i64) -> i64 {\n\
    let buf: Aligned<32, [4]i64> = [1, 2, 3, 4]\n\
    var idx: Idx<16> = 0\n\
    var acc: i64 = 0\n\
    for i in 0..n {\n\
        acc = acc + buf[i] + buf[i]\n\
        idx = idx + 1\n\
    }\n\
    let p: Disjoint<Packet> = Packet { tag: 3, value: acc }\n\
    let q: Soa<[2]i64> = [4, 5]\n\
    return p.value + q[1] + (idx as i64)\n\
    }\n\
    fn main() { print_i64(work(4)) }\n";

#[test]
fn qualified_types_compile_and_preserve_results() {
    let raw = crate::opt_stage5_tests::lower_raw(QUALIFIED);
    let before = function(&raw, "work").clone();
    let program = optimized(QUALIFIED);
    let after = function(&program, "work");
    for input in 0..=4 {
        let expected = crate::opt_fuzz_tests::execute(&before, input).map(|pair| pair.0);
        let actual = crate::opt_fuzz_tests::execute(after, input).map(|pair| pair.0);
        assert_eq!(actual, expected, "input {input}");
    }
}

#[test]
fn local_aligned_buffer_gets_aligned_slot() {
    let source = "fn work() -> i64 {\n\
        let buf: Aligned<64, [4]i64> = [1, 2, 3, 4]\n\
        return buf[0] + buf[3]\n\
        }\n\
        fn main() { print_i64(work()) }\n";
    let raw = crate::opt_stage5_tests::lower_raw(source);
    let func = function(&raw, "work");
    assert!(
        func.slots
            .iter()
            .any(|slot| slot.bytes == 32 && slot.align >= 64),
        "expected a 64-byte aligned local slot, got {:?}",
        func.slots
    );
    let program = optimized(source);
    let before = function(&raw, "work").clone();
    let after = function(&program, "work");
    let expected = crate::opt_fuzz_tests::execute(&before, 0).map(|pair| pair.0);
    let actual = crate::opt_fuzz_tests::execute(after, 0).map(|pair| pair.0);
    assert_eq!(actual, expected);
}

#[test]
fn aligned_aggregate_parameter_gets_aligned_slot() {
    let source = "fn consume(buf: Aligned<64, [4]i64>) -> i64 {\n\
        return buf[0] + buf[1] * 2 + buf[2] * 3 + buf[3] * 4\n\
        }\n\
        fn work(n: i64) -> i64 {\n\
        let buf: Aligned<64, [4]i64> = [n, n + 1, n + 2, n + 3]\n\
        return consume(buf)\n\
        }\n\
        fn main() { print_i64(work(4)) }\n";
    let raw = crate::opt_stage5_tests::lower_raw(source);
    let consume = function(&raw, "consume");
    assert!(
        consume
            .slots
            .iter()
            .any(|slot| slot.bytes == 32 && slot.align >= 64),
        "expected a 64-byte aligned parameter slot, got {:?}",
        consume.slots
    );
    let program = optimized(source);
    let after = function(&program, "work");
    for input in 0..=4 {
        let actual = crate::opt_fuzz_tests::execute(after, input).map(|pair| pair.0);
        assert_eq!(actual, Some(10 * input + 20), "input {input}");
    }
}

#[test]
fn qualified_pointer_index_reads_match_raw() {
    let source = "fn work(n: i64) -> i64 {\n\
        var xs: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
        var idx: Idx<32> = 0\n\
        var sum: i64 = 0\n\
        for i in 0..n {\n\
            sum = sum + xs[i]\n\
            idx = idx + 1\n\
        }\n\
        return sum + (idx as i64)\n\
        }\n\
        fn main() { print_i64(work(8)) }\n";
    let raw = crate::opt_stage5_tests::lower_raw(source);
    let before = function(&raw, "work").clone();
    let program = optimized(source);
    let after = function(&program, "work");
    for input in 0..=8 {
        let expected = crate::opt_fuzz_tests::execute(&before, input).map(|pair| pair.0);
        let actual = crate::opt_fuzz_tests::execute(after, input).map(|pair| pair.0);
        assert_eq!(actual, expected, "input {input}");
    }
}

#[test]
fn own_local_buffer_reuses_dead_unique_slot() {
    let source = "fn work(n: i64) -> i64 {\n\
        let first: Own<[4]i64> = [n + 1, n + 2, n + 3, n + 4]\n\
        let partial: i64 = first[0] + first[3]\n\
        let second: [4]i64 = [n + 10, n + 11, n + 12, n + 13]\n\
        return partial + second[0] * 2 + second[2]\n\
        }\n\
        fn main() { print_i64(work(4)) }\n";
    let raw = crate::opt_stage5_tests::lower_raw(source);
    let before = function(&raw, "work").clone();
    assert!(
        before
            .slots
            .iter()
            .any(|slot| slot.unique && slot.bytes == 32),
        "expected a unique 32-byte slot, got {:?}",
        before.slots
    );
    let mut direct = before.clone();
    let slot_count = direct.slots.len();
    assert!(crate::opt_unique_reuse::reuse_unique_slots(&mut direct));
    assert_eq!(direct.slots.len(), slot_count - 1);
    let program = optimized(source);
    let after = function(&program, "work");
    assert!(after.slots.len() < before.slots.len());
    for input in 0..=4 {
        let expected = crate::opt_fuzz_tests::execute(&before, input).map(|pair| pair.0);
        let actual = crate::opt_fuzz_tests::execute(after, input).map(|pair| pair.0);
        assert_eq!(actual, expected, "input {input}");
    }
}

#[test]
fn disjoint_buffers_skip_alias_checks_and_preserve_results() {
    let source = "fn work(n: i64) -> i64 {\n\
        var first: Disjoint<[4]i64> = [n, n + 1, n + 2, n + 3]\n\
        var second: Disjoint<[4]i64> = [n + 4, n + 5, n + 6, n + 7]\n\
        var acc: i64 = 0\n\
        for i in 0..4 {\n\
            second[i] = second[i] + first[i]\n\
            acc = acc + second[i]\n\
        }\n\
        return acc\n\
        }\n\
        fn main() { print_i64(work(4)) }\n";
    let raw = crate::opt_stage5_tests::lower_raw(source);
    let before = function(&raw, "work").clone();
    let disjoint: Vec<crate::ids::MirSlotId> = before
        .slots
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.disjoint && slot.bytes == 32)
        .map(|(index, _)| crate::ids::MirSlotId::new(index))
        .collect();
    assert!(
        disjoint.len() >= 2,
        "expected two disjoint slots: {:?}",
        before.slots
    );
    let first = crate::opt_polyhedral_env::Root::Slot(disjoint[0]);
    let second = crate::opt_polyhedral_env::Root::Slot(disjoint[1]);
    assert_eq!(
        crate::opt_qualifier_facts::classify_roots(&before, first, second),
        crate::opt_qualifier_facts::RootAlias::Disjoint
    );
    assert!(!crate::opt_qualifier_facts::roots_may_alias(
        &before, first, second
    ));
    assert!(crate::opt_qualifier_facts::may_alias_without_check(
        &before, first, second
    ));
    let program = optimized(source);
    let after = function(&program, "work");
    for input in 0..=4 {
        let expected = crate::opt_fuzz_tests::execute(&before, input).map(|pair| pair.0);
        let actual = crate::opt_fuzz_tests::execute(after, input).map(|pair| pair.0);
        assert_eq!(actual, expected, "input {input}");
    }
}

fn slot_access_count(function: &crate::ir::MirFunction, slot: crate::ids::MirSlotId) -> usize {
    let addrs = crate::opt_contraction_addr::analyze(function);
    let mut count = 0;
    for block in &function.blocks {
        for instr in &block.instrs {
            let hits = match instr {
                crate::ir::MirInstr::Store { address, .. }
                | crate::ir::MirInstr::StoreBe { address, .. }
                | crate::ir::MirInstr::Zero { address, .. }
                | crate::ir::MirInstr::Load { address, .. }
                | crate::ir::MirInstr::LoadBe { address, .. } => {
                    addrs.get(address).is_some_and(|addr| addr.root == slot)
                }
                crate::ir::MirInstr::MemCopy { dest, source, .. } => [dest, source]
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
fn disjoint_temp_array_is_contracted() {
    let source = "fn work(n: i64) -> i64 {\n\
        var temp: Disjoint<[8]i64> = [0; 8]\n\
        var out: Disjoint<[8]i64> = [0; 8]\n\
        for i in 0..n {\n\
            temp[i] = i * 3 + 1\n\
            out[i] = temp[i] + 2\n\
        }\n\
        return out[3] + out[6]\n\
        }\n\
        fn main() { print_i64(work(8)) }\n";
    let raw = crate::opt_stage5_tests::lower_raw(source);
    let before = function(&raw, "work").clone();
    assert!(
        before
            .slots
            .iter()
            .filter(|slot| slot.disjoint && slot.bytes == 64)
            .count()
            >= 2,
        "expected disjoint temporary slots: {:?}",
        before.slots
    );
    let mut direct = before.clone();
    let slot_index = direct
        .slots
        .iter()
        .position(|slot| slot.disjoint && slot.bytes == 64)
        .expect("disjoint temporary slot");
    let slot = crate::ids::MirSlotId::new(slot_index);
    let accesses_before = slot_access_count(&direct, slot);
    crate::opt_contraction::contract_arrays(&mut direct);
    assert!(accesses_before > 0);
    assert_eq!(slot_access_count(&direct, slot), 0);
    let program = optimized(source);
    let after = function(&program, "work");
    for input in 1..=8 {
        let expected = crate::opt_fuzz_tests::execute(&before, input).map(|pair| pair.0);
        let actual = crate::opt_fuzz_tests::execute(after, input).map(|pair| pair.0);
        assert_eq!(actual, expected, "input {input}");
    }
}
