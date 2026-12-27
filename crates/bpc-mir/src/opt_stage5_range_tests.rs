use crate::ir::MirInstr;
use crate::opt_stage5_tests::{function, optimized};

#[test]
fn exposes_nonnegative_offsets_in_loop() {
    let program = optimized(
        "fn main() {\n let base: i64 = mem_alloc(80)\n var i: i64 = 0\n while i < 10 {\n  let v: i64 = mem_read_i64(base, i * 8)\n  print_i64(v)\n  i += 1\n }\n mem_free(base)\n}",
    );
    let main = function(&program, "main");
    let rows = crate::nonnegative_positions(main);
    let mut found = false;
    for (block_index, block) in main.blocks.iter().enumerate() {
        for (position, instr) in block.instrs.iter().enumerate() {
            if let MirInstr::Call { args, .. } = instr
                && let Some(offset) = args.get(1)
                && let Some(row) = rows
                    .get(block_index)
                    .and_then(|block| block.get(position))
                    .and_then(|row| row.get(offset.index()))
                && *row
            {
                found = true;
            }
        }
    }
    assert!(found);
}

#[test]
fn slot_loads_keep_masked_range() {
    let program = crate::opt_stage5_tests::lower_raw(
        "fn main() {\n var s: [4]i64\n var i: i64 = 0\n while i < 4 {\n  s[i] = (i * 2147483647) & 4294967295\n  i += 1\n }\n print_i64(s[1])\n}",
    );
    let main = function(&program, "main");
    let slots = crate::opt_slot_range::SlotRanges::build(main);
    let mut checked = false;
    for block in &main.blocks {
        for instr in &block.instrs {
            if let MirInstr::Load { address, ty, .. } = instr
                && !matches!(ty, bpc_typecheck::Ty::Bool)
                && let Some(range) = slots.load_range(*address)
            {
                assert!(range.lo >= 0 && range.hi <= 0xffff_ffff);
                checked = true;
            }
        }
    }
    assert!(checked);
}

#[test]
fn escaped_sret_slot_widens_copied_slots() {
    let program = crate::opt_stage5_tests::lower_raw(
        "struct ProbePair { value: i64 }\nfn build_probe(seed: i64) -> ProbePair {\n return ProbePair { value: seed + 1 }\n}\nfn main() {\n var payload: ProbePair = build_probe(41)\n print_i64(payload.value)\n}",
    );
    let main = function(&program, "main");
    let slots = crate::opt_slot_range::SlotRanges::build(main);
    let mut checked = false;
    for block in &main.blocks {
        for instr in &block.instrs {
            if let MirInstr::Load { address, ty, .. } = instr
                && !matches!(ty, bpc_typecheck::Ty::Bool)
                && let Some(range) = slots.load_range(*address)
            {
                assert_eq!(range, crate::Range::top());
                checked = true;
            }
        }
    }
    assert!(checked);
}

#[test]
fn bitwise_ranges_bound_nonnegative_operands() {
    use bpc_parser::ast::BinaryOp;
    let left = crate::Range { lo: 0, hi: 1000 };
    let right = crate::Range { lo: 0, hi: 500 };
    for op in [BinaryOp::BitOr, BinaryOp::BitXor] {
        let range = crate::opt_range_ops::binary_range(op, left, right);
        assert_eq!(range.lo, 0);
        assert!(range.hi >= 1000 && range.hi <= 1023);
    }
    let mixed = crate::Range { lo: -5, hi: 7 };
    assert_eq!(
        crate::opt_range_ops::binary_range(BinaryOp::BitXor, mixed, left),
        crate::Range::top()
    );
}
