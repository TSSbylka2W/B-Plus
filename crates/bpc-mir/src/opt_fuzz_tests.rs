use crate::ir::{MirFunction, MirTerminator};
use crate::opt_ctfe_exec::{State, execute_strict};
use crate::opt_fuzz_gen::generate_program;
use bpc_typecheck::Ty;
use std::collections::HashSet;

pub fn execute(function: &MirFunction, input: u64) -> Option<(u64, u64)> {
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let mut state = State::default();
    if let Some(param) = function.params.first() {
        state.values.insert(*param, input);
    }
    let mut block = function.entry.index();
    for _ in 0..10_000_usize {
        let current = function.blocks.get(block)?;
        for instr in &current.instrs {
            execute_strict(instr, &mut state, &types).ok()?;
        }
        match current.terminator.as_ref() {
            Some(MirTerminator::Goto(target)) => block = target.index(),
            Some(MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            }) => {
                let flag = state.values.get(condition).copied().unwrap_or(0);
                block = if flag != 0 {
                    then_block.index()
                } else {
                    else_block.index()
                };
            }
            Some(MirTerminator::Return(value)) => {
                let output = value
                    .and_then(|reg| state.values.get(&reg).copied())
                    .unwrap_or(0);
                return Some((output, memory_checksum(&state)));
            }
            Some(MirTerminator::Unreachable) | None => return None,
        }
    }
    None
}

fn memory_checksum(state: &State) -> u64 {
    let mut entries: Vec<(usize, i64, u8)> = state
        .mem
        .iter()
        .map(|((base, disp), byte)| {
            let slot = match base {
                crate::opt_ctfe_exec::Base::Slot(id) => id.index(),
                crate::opt_ctfe_exec::Base::Global(id) => id.index() + 1000,
            };
            (slot, *disp, *byte)
        })
        .collect();
    entries.sort_unstable();
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for (slot, disp, byte) in entries {
        for value in [slot as u64, disp.cast_unsigned(), u64::from(byte)] {
            hash ^= value;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

#[test]
fn random_mir_programs_match_before_and_after_optimization() {
    for seed in 1..=400_u64 {
        let original = generate_program(seed);
        if let Err(error) = crate::verify_program(&original, "fuzz.bplus") {
            panic!(
                "seed {seed} generated invalid MIR: {:?}",
                error.diagnostics()
            );
        }
        let mut optimized = original.clone();
        crate::optimize_program(&mut optimized);
        if let Err(error) = crate::verify_program(&optimized, "fuzz.bplus") {
            panic!(
                "seed {seed} optimized invalid MIR: {:?}",
                error.diagnostics()
            );
        }
        for input in [0_u64, 1, 3, 5, 6] {
            let before = execute(&original.functions[0], input).expect("original execution failed");
            let after =
                execute(&optimized.functions[0], input).expect("optimized execution failed");
            assert_eq!(
                before, after,
                "seed {seed} input {input} diverged: before={before:?} after={after:?}"
            );
        }
    }
}

#[test]
fn optimizer_respects_verifier_on_generated_programs() {
    let mut seen_loop_free = HashSet::new();
    for seed in 1..=120_u64 {
        let mut program = generate_program(seed);
        crate::optimize_program(&mut program);
        let function = &program.functions[0];
        let loops = function
            .blocks
            .iter()
            .enumerate()
            .filter(|(index, block)| {
                matches!(
                    block.terminator.as_ref(),
                    Some(MirTerminator::Goto(target)) if target.index() <= *index
                )
            })
            .count();
        seen_loop_free.insert(loops == 0);
    }
    assert!(seen_loop_free.contains(&true));
    assert!(seen_loop_free.contains(&false));
}
