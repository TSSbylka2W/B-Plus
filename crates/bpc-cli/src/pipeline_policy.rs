use bpc_diagnostics::Diagnostic;
use bpc_mir::{MirInstr, MirProgram};
use std::cell::Cell;
use std::path::PathBuf;

thread_local! {
    static LAST_PROTECTION: Cell<u8> = const { Cell::new(0) };
}

pub fn last_loop_protection() -> u8 {
    LAST_PROTECTION.with(|cell| cell.get())
}

fn workspace_root() -> PathBuf {
    crate::neuro_cmd::workspace_root().unwrap_or_else(|_| {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    })
}

fn has_vector_ops(program: &MirProgram) -> bool {
    program
        .functions
        .iter()
        .flat_map(|function| function.blocks.iter())
        .any(|block| {
            block.instrs.iter().any(|instr| {
                matches!(
                    instr,
                    MirInstr::VectorBinary { .. }
                        | MirInstr::VectorCompare { .. }
                        | MirInstr::VectorUnary { .. }
                        | MirInstr::ScanEq { .. }
                        | MirInstr::ShuffleLut { .. }
                        | MirInstr::VectorSimd { .. }
                )
            })
        })
}

fn protection_mask(program: &MirProgram, options: bpc_mir::OptimizeOptions) -> u8 {
    let vectors = has_vector_ops(program);
    let planned_vector = options.vectorize_first()
        || options.vectorize_second()
        || options.force_lanes.is_some_and(|lanes| lanes > 1);
    let mut mask = 0_u8;
    if vectors || planned_vector {
        mask |= bpc_llvm::LOOP_PROTECT_VECTORIZE;
    }
    if vectors || options.force_unroll() {
        mask |= bpc_llvm::LOOP_PROTECT_UNROLL;
    }
    mask
}

pub fn optimize_with_policy(mir: &mut MirProgram, file: &str) -> Result<(), Vec<Diagnostic>> {
    let root = workspace_root();
    let options = bpc_neuro::opt_twist::select_options(&root, mir);
    let backup = mir.clone();
    bpc_mir::optimize_program_with_options(mir, &options);
    if bpc_mir::verify_program(mir, file).is_ok() {
        let mask = protection_mask(mir, options);
        LAST_PROTECTION.with(|cell| cell.set(mask));
        return Ok(());
    }
    *mir = backup;
    let granlund = bpc_mir::OptimizeOptions::granlund();
    bpc_mir::optimize_program_with_granlund(mir);
    let mask = protection_mask(mir, granlund);
    LAST_PROTECTION.with(|cell| cell.set(mask));
    bpc_mir::verify_program(mir, file).map_err(|error| error.into_diagnostics())
}
