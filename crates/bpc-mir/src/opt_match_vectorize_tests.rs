use crate::ir::MirInstr;
use crate::opt_inline::resolve_functions;
use crate::opt_match_vectorize::vectorize_matches;
use crate::opt_stage5_tests::lower_raw;
use bpc_hir::BuiltinFunction;
use std::collections::HashMap;

fn pause_calls(
    function: &crate::ir::MirFunction,
    builtins: &HashMap<bpc_hir::FunctionId, BuiltinFunction>,
) -> usize {
    let resolved = resolve_functions(function);
    function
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
                == Some(BuiltinFunction::CpuPause)
        })
        .count()
}

#[test]
fn inserts_pause_into_atomic_wait_loop() {
    let mut program = lower_raw(
        "fn nudge(x: i64) -> i64 {\n\
        cpu_pause()\n\
        return x\n\
        }\n\
        fn wait(flag: i64) -> i64 {\n\
        var spins: i64 = 0\n\
        while atomic_load(flag) == 0 && spins < 8 { spins += 1 }\n\
        return spins\n\
        }\n\
        fn main() {\n\
        let flag: i64 = mem_alloc_zeroed(8)\n\
        if flag == 0 { return }\n\
        atomic_store(flag, 1)\n\
        print_i64(wait(flag) + nudge(1))\n\
        mem_free(flag)\n\
        }\n",
    );
    let builtins: HashMap<_, BuiltinFunction> = program.builtins.iter().copied().collect();
    let Some(wait) = program
        .functions
        .iter_mut()
        .find(|function| function.name == "wait")
    else {
        panic!("wait");
    };
    assert_eq!(pause_calls(wait, &builtins), 0);
    assert!(vectorize_matches(wait, &builtins));
    assert_eq!(pause_calls(wait, &builtins), 1);
}
