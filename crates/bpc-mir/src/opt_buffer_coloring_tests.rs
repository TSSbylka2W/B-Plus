use crate::ir::MirInstr;
use crate::opt_buffer_coloring::color_buffers;
use crate::opt_inline::resolve_functions;
use crate::opt_stage5_tests::lower_raw;
use bpc_hir::BuiltinFunction;
use std::collections::HashMap;

#[test]
fn reuses_freed_buffer_for_later_allocation() {
    let mut program = lower_raw(
        "fn main() {\n\
        let a: i64 = mem_alloc_zeroed(64)\n\
        let x: i64 = mem_write_i64(a, 0, 7)\n\
        print_i64(mem_read_i64(a, 0) + x)\n\
        mem_free(a)\n\
        let b: i64 = mem_alloc_zeroed(32)\n\
        print_i64(mem_read_i64(b, 0))\n\
        }\n",
    );
    let builtins: HashMap<_, BuiltinFunction> = program.builtins.iter().copied().collect();
    let Some(main) = program
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
    else {
        panic!("main");
    };
    assert!(color_buffers(main, &builtins));
    let resolved = resolve_functions(main);
    let allocs = main
        .blocks
        .iter()
        .flat_map(|block| block.instrs.iter())
        .filter(|instr| {
            let MirInstr::Call { callee, .. } = instr else {
                return false;
            };
            resolved
                .get(callee)
                .and_then(|id| builtins.get(id).copied())
                == Some(BuiltinFunction::MemAllocZeroed)
        })
        .count();
    assert_eq!(allocs, 1);
    assert!(main.blocks.iter().any(|block| {
        block
            .instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::Zero { bytes: 32, .. }))
    }));
}
