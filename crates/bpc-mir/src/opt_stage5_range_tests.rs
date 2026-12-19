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
