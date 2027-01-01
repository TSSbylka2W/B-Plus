use bpc_diagnostics::Diagnostic;
use bpc_mir::{MirInstr, MirProgram, OptimizeOptions, ScopePolicy};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

const MODE_INSTRUMENT: u8 = 1;
const MODE_RELEASE: u8 = 2;

thread_local! {
    static LAST_PROTECTION: Cell<u8> = const { Cell::new(0) };
    static COMPILE_MODE: Cell<u8> = const { Cell::new(0) };
    static AUTO_TUNE: Cell<bool> = const { Cell::new(false) };
    static ACTIVE_PROFILE: RefCell<Option<HashMap<String, Vec<u64>>>> = const { RefCell::new(None) };
}

pub fn set_auto_tune(enabled: bool) {
    AUTO_TUNE.with(|cell| cell.set(enabled));
}

pub fn auto_tune_enabled() -> bool {
    AUTO_TUNE.with(|cell| cell.get())
}

pub fn set_harvest(enabled: bool) {
    bpc_neuro::opt_twist::set_harvest_enabled(enabled);
}

pub fn profile_hits_snapshot() -> Option<HashMap<String, Vec<u64>>> {
    ACTIVE_PROFILE.with(|slot| slot.borrow().clone())
}

fn publish_profile(profile: Option<&bpc_mir::Profile>) {
    let value = profile.map(|value| value.functions.clone());
    ACTIVE_PROFILE.with(|slot| *slot.borrow_mut() = value);
}

pub fn last_loop_protection() -> u8 {
    LAST_PROTECTION.with(|cell| cell.get())
}

pub fn set_compile_mode(instrument: bool, release: bool) {
    let mut bits = 0_u8;
    if instrument {
        bits |= MODE_INSTRUMENT;
    }
    if release {
        bits |= MODE_RELEASE;
    }
    COMPILE_MODE.with(|cell| cell.set(bits));
}

pub fn profile_instrument_enabled() -> bool {
    COMPILE_MODE.with(|cell| cell.get() & MODE_INSTRUMENT != 0)
}

fn release_profile_enabled() -> bool {
    COMPILE_MODE.with(|cell| cell.get() & MODE_RELEASE != 0)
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

fn protection_mask(program: &MirProgram, options: OptimizeOptions) -> u8 {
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

fn scope_mask(program: &MirProgram, policy: &ScopePolicy) -> u8 {
    let mut mask = 0_u8;
    for options in policy.functions.values().chain(policy.loops.values()) {
        mask |= protection_mask(program, *options);
    }
    mask
}

fn apply_hybrid_override(program: &MirProgram, scope: &mut ScopePolicy) {
    let Ok(raw) = std::env::var("BPC_HYBRID_PERCENT") else {
        return;
    };
    let Ok(percent) = raw.trim().parse::<u8>() else {
        return;
    };
    if percent == 0 || percent > 100 {
        return;
    }
    for function in &program.functions {
        for item in bpc_mir::find_loops(function) {
            scope.devices.insert(
                (function.name.clone(), item.header),
                bpc_mir::TargetDevice::HybridSplit {
                    gpu_percent: percent,
                },
            );
        }
    }
}

pub fn optimize_with_policy(mir: &mut MirProgram, file: &str) -> Result<(), Vec<Diagnostic>> {
    let root = workspace_root();
    let instrument = profile_instrument_enabled();
    let profile = if !instrument && release_profile_enabled() {
        bpc_mir::load_profile(&root.join(".bpc").join("profile.bin")).ok()
    } else {
        None
    };
    publish_profile(profile.as_ref());
    if auto_tune_enabled() && release_profile_enabled() {
        let _ = bpc_neuro::opt_twist::auto_tune_program(&root, mir, profile.as_ref());
    }
    let options = bpc_neuro::opt_twist::select_options(&root, mir);
    let empty = bpc_mir::Profile::new();
    let active_profile = profile.as_ref().unwrap_or(&empty);
    let mut scope = bpc_neuro::opt_twist::select_program_policy_with_source(
        &root,
        mir,
        profile.as_ref(),
        Some(std::path::Path::new(file)),
    );
    apply_hybrid_override(mir, &mut scope);
    let backup = mir.clone();
    let lowered = crate::hybrid_lower::lower_program(mir, &scope);
    if lowered > 0 && bpc_mir::verify_program(mir, file).is_err() {
        *mir = backup.clone();
    }
    if std::env::var("BPC_HYBRID_DEBUG").is_ok() {
        eprintln!("hybrid lowered={lowered}");
    }
    bpc_mir::optimize_program_with_scope(mir, active_profile, &scope);
    if bpc_mir::verify_program(mir, file).is_ok() {
        let mask = protection_mask(mir, options) | scope_mask(mir, &scope);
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
