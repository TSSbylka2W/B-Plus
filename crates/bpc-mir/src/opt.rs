use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirProgram};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

pub use crate::opt_const::{const_instr, set_const};

thread_local! {
    static PASS_PROFILE: std::cell::RefCell<std::collections::BTreeMap<&'static str, (f64, u64)>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

fn profile_pass(name: &'static str, start: std::time::Instant) {
    if std::env::var_os("BPC_PROFILE_PASSES").is_none() {
        return;
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    let _ = PASS_PROFILE.try_with(|cell| {
        if let Ok(mut map) = cell.try_borrow_mut() {
            let entry = map.entry(name).or_insert((0.0, 0));
            entry.0 += ms;
            entry.1 += 1;
        }
    });
}

fn dump_profile() {
    if std::env::var_os("BPC_PROFILE_PASSES").is_none() {
        return;
    }
    let _ = PASS_PROFILE.try_with(|cell| {
        if let Ok(map) = cell.try_borrow() {
            for (name, (ms, calls)) in map.iter() {
                eprintln!("PASS {name}: {ms:.2} ms calls={calls}");
            }
        }
    });
}

pub fn optimize_program(program: &mut MirProgram) {
    optimize_program_with_profile(program, &crate::opt_pgo::Profile::new());
}

pub fn optimize_program_with_granlund(program: &mut MirProgram) {
    optimize_program_internal(program, &crate::opt_pgo::Profile::new(), true);
}

pub fn optimize_program_with_profile(program: &mut MirProgram, profile: &crate::opt_pgo::Profile) {
    optimize_program_internal(program, profile, false);
}

fn optimize_program_internal(
    program: &mut MirProgram,
    profile: &crate::opt_pgo::Profile,
    full_granlund: bool,
) {
    crate::opt_telemetry::reset_opt_report();
    let builtins: HashMap<FunctionId, BuiltinFunction> = program.builtins.iter().copied().collect();
    let phase_start = std::time::Instant::now();
    crate::opt_whole_program::specialize_constants(program);
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        optimize_function(function, &builtins, false, full_granlund);
    }
    profile_pass("phase_first", phase_start);
    let phase_start = std::time::Instant::now();
    let _ = crate::opt_inline::inline_program(program);
    let _ = crate::opt_partial_eval::specialize_program(program);
    crate::opt_whole_program::specialize_constants(program);
    profile_pass("phase_inline2", phase_start);
    let phase_start = std::time::Instant::now();
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        optimize_function(function, &builtins, true, full_granlund);
    }
    profile_pass("phase_second", phase_start);
    let phase_start = std::time::Instant::now();
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        crate::opt_algebra_simd::lower_vector_simd(function);
        verify_after_pass(function, "lower_vector_simd");
    }
    profile_pass("phase_lower_simd", phase_start);
    let phase_start = std::time::Instant::now();
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        crate::opt_prefetch::optimize_prefetch(function);
        verify_after_pass(function, "optimize_prefetch");
    }
    profile_pass("phase_prefetch", phase_start);
    let phase_start = std::time::Instant::now();
    crate::opt_return_range::infer_return_ranges(program);
    profile_pass("phase_return_range", phase_start);
    let phase_start = std::time::Instant::now();
    crate::opt_string_free::free_strings(program);
    for function in &program.functions {
        if function.secret {
            continue;
        }
        verify_after_pass(function, "free_strings");
    }
    profile_pass("phase_free_strings", phase_start);
    crate::opt_pgo::apply_profile(program, profile);
    dump_profile();
}

fn verify_after_pass(function: &MirFunction, stage: &str) {
    if !cfg!(debug_assertions) {
        return;
    }
    #[cfg(debug_assertions)]
    debug_assert!(
        crate::verify::verify_one(function),
        "MIR verifier rejected `{}` after {stage}",
        function.name
    );
    #[cfg(not(debug_assertions))]
    let _ = (function, stage);
}

pub fn optimize_function_before_polyhedral(function: &mut MirFunction) {
    optimize_function_core(function, true, false);
}

#[cfg(test)]
pub fn optimize_function_before_stream_fusion(function: &mut MirFunction) {
    optimize_function_core(function, false, false);
}

fn optimize_core_prepare(function: &mut MirFunction) {
    crate::opt_const::fold_constants(function);
    verify_after_pass(function, "fold_constants");
    crate::opt_cfg::remove_unreachable(function);
    crate::opt_cfg_thread::simplify_gotos(function);
    verify_after_pass(function, "simplify_gotos");
    crate::opt_cast::lower_noop_casts(function);
    verify_after_pass(function, "lower_noop_casts");
    crate::opt_bitplane::fold_bitplane(function);
    verify_after_pass(function, "fold_bitplane");
    crate::opt_copy::propagate_copies(function);
    crate::opt_assign::coalesce_into_def(function);
    crate::opt_copy::coalesce_single_def_copies(function);
    crate::opt_slot_copy::forward_slot_copies(function);
}

const MAX_HEAVY_INSTRS: usize = 800;

fn instr_count(function: &MirFunction) -> usize {
    function.blocks.iter().map(|block| block.instrs.len()).sum()
}

fn reduce_divisions(function: &mut MirFunction, full_granlund: bool) {
    let start = std::time::Instant::now();
    crate::opt_hensel::reduce_hensel(function);
    profile_pass("hensel", start);
    verify_after_pass(function, "reduce_hensel");
    let start = std::time::Instant::now();
    if full_granlund {
        crate::opt_granlund::reduce_granlund(function);
    } else {
        crate::opt_granlund::reduce_granlund_unsigned(function);
    }
    profile_pass("granlund", start);
    verify_after_pass(function, "reduce_granlund");
}

fn run_early_parity_passes(function: &mut MirFunction) {
    crate::opt_select::select_diamonds(function);
    verify_after_pass(function, "early_select_diamonds");
    crate::opt_if_convert::convert_if_statements(function);
    verify_after_pass(function, "early_if_convert");
    crate::opt_copy::propagate_copies(function);
    crate::opt_cfg::eliminate_dead_code(function);
    verify_after_pass(function, "early_copy_propagation");
    crate::opt_select_div::specialize_select_divisions(function);
    verify_after_pass(function, "early_select_divisions");
}

fn optimize_function_core(function: &mut MirFunction, stream_fusion: bool, full_granlund: bool) {
    let core_start = std::time::Instant::now();
    optimize_core_prepare(function);
    if instr_count(function) > MAX_HEAVY_INSTRS {
        crate::opt_dse::eliminate_dead_stores(function);
        crate::opt_cfg::eliminate_dead_code(function);
        crate::opt_cfg_thread::simplify_gotos(function);
        return;
    }
    let start = std::time::Instant::now();
    crate::opt_bce::eliminate_bounds_checks(function);
    profile_pass("bce", start);
    verify_after_pass(function, "eliminate_bounds_checks");
    let start = std::time::Instant::now();
    crate::opt_strength::reduce_strength(function);
    profile_pass("strength", start);
    let parity_hits = crate::opt_parity::simplify_parity_remainders(function);
    verify_after_pass(function, "simplify_parity_remainders");
    if parity_hits > 0 {
        run_early_parity_passes(function);
    }
    reduce_divisions(function, full_granlund);
    crate::opt_hensel_div::reduce_hensel_divisibility(function);
    verify_after_pass(function, "reduce_hensel_divisibility");
    let start = std::time::Instant::now();
    crate::opt_algebra::simplify_algebra(function);
    profile_pass("algebra", start);
    crate::opt_anf::simplify_anf(function);
    verify_after_pass(function, "simplify_anf");
    crate::opt_superopt::reduce_superopt(function);
    verify_after_pass(function, "reduce_superopt");
    let start = std::time::Instant::now();
    crate::opt_egraph::reduce_egraph(function);
    profile_pass("egraph", start);
    verify_after_pass(function, "reduce_egraph");
    crate::opt_conv_fft::reduce_conv_fft(function);
    verify_after_pass(function, "reduce_conv_fft");
    crate::opt_dual_numbers::reduce_dual_products(function);
    verify_after_pass(function, "reduce_dual_products");
    crate::opt_bilinear::reduce_bilinear(function);
    verify_after_pass(function, "reduce_bilinear");
    let start = std::time::Instant::now();
    crate::opt_egraph::reduce_egraph_light(function);
    profile_pass("egraph_light", start);
    verify_after_pass(function, "reduce_egraph_light");
    crate::opt_synth_bridge::optimize_synth_bridge(function);
    verify_after_pass(function, "optimize_synth_bridge");
    crate::opt_closed_form::reduce_closed_form(function);
    verify_after_pass(function, "reduce_closed_form");
    crate::opt_gosper::reduce_gosper(function);
    verify_after_pass(function, "reduce_gosper");
    let start = std::time::Instant::now();
    crate::opt_branch::fold_proven_branches(function);
    profile_pass("proven", start);
    crate::opt_cfg::remove_unreachable(function);
    let start = std::time::Instant::now();
    crate::opt_lattice_flow::fold_lattice_branches(function);
    profile_pass("fold_lattice", start);
    verify_after_pass(function, "fold_lattice_branches");
    crate::opt_cfg::remove_unreachable(function);
    crate::opt_select::select_diamonds(function);
    verify_after_pass(function, "select_diamonds");
    crate::opt_if_convert::convert_if_statements(function);
    verify_after_pass(function, "convert_if_statements");
    crate::opt_store_select::select_store_diamonds(function);
    verify_after_pass(function, "select_store_diamonds");
    crate::opt_lut_synth::synthesize_luts(function);
    verify_after_pass(function, "synthesize_luts");
    crate::opt_select_div::specialize_select_divisions(function);
    let start = std::time::Instant::now();
    crate::opt_chain::simplify_address_chains(function);
    profile_pass("chains", start);
    let start = std::time::Instant::now();
    crate::opt_mem::forward_memory(function);
    profile_pass("forward_mem", start);
    crate::opt_copy::propagate_copies(function);
    crate::opt_copy::coalesce_single_def_copies(function);
    verify_after_pass(function, "forward_memory");
    crate::opt_unique_reuse::reuse_unique_slots(function);
    verify_after_pass(function, "reuse_unique_slots");
    crate::opt_sparse::reuse_sparse_guards(function);
    verify_after_pass(function, "reuse_sparse_guards");
    crate::opt_licm::hoist_invariants(function);
    verify_after_pass(function, "hoist_invariants");
    if stream_fusion {
        crate::opt_stream_fusion::fuse_streams(function);
        verify_after_pass(function, "fuse_streams");
        crate::opt_contraction::contract_arrays(function);
        verify_after_pass(function, "contract_arrays");
    }
    crate::opt_monoid::split_monoid_loops(function);
    verify_after_pass(function, "split_monoid_loops");
    crate::opt_ctfe::fold_constant_loops(function);
    verify_after_pass(function, "fold_constant_loops");
    crate::opt_copy_loop::lower_copy_loops(function);
    verify_after_pass(function, "lower_copy_loops");
    crate::opt_dse::eliminate_dead_stores(function);
    crate::opt_cfg::eliminate_dead_code(function);
    crate::opt_cfg_thread::simplify_gotos(function);
    profile_pass("core_total", core_start);
    verify_after_pass(function, "eliminate_dead_stores");
}

fn vectorize_and_split(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    let mut changed = crate::opt_vectorize::vectorize_loops(function, builtins);
    verify_after_pass(function, "vectorize");
    let model = crate::opt_hw_model::HwModel::detect();
    if crate::opt_multiversion::split_loops_with_builtins(function, &model, builtins) {
        changed = true;
        verify_after_pass(function, "split_loops");
    }
    changed
}

fn optimize_function(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    vectorize: bool,
    full_granlund: bool,
) {
    let fn_start = std::time::Instant::now();
    let heavy = instr_count(function) > MAX_HEAVY_INSTRS;
    if full_granlund {
        optimize_function_core(function, true, true);
    } else {
        optimize_function_before_polyhedral(function);
    }
    if heavy {
        return;
    }
    crate::opt_tropical::reduce_tropical(function, builtins);
    verify_after_pass(function, "reduce_tropical");
    let start = std::time::Instant::now();
    crate::opt_polyhedral::optimize_polyhedral(function);
    profile_pass("polyhedral", start);
    verify_after_pass(function, "optimize_polyhedral");
    if vectorize {
        let model = crate::opt_roofline::RooflineModel::detect();
        for report in crate::opt_roofline::analyze_roofline(function, &model) {
            crate::opt_telemetry::record_roofline(report);
        }
        let start = std::time::Instant::now();
        vectorize_and_split(function, builtins);
        profile_pass("vectorize", start);
    }
    let start = std::time::Instant::now();
    optimize_function_tail(function, builtins);
    profile_pass("tail_total", start);
    profile_pass("fn_total", fn_start);
}

fn optimize_function_tail(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) {
    crate::opt_memory_pack::optimize_memory_pack(function, builtins);
    verify_after_pass(function, "optimize_memory_pack");
    crate::opt_buffer_coloring::color_buffers(function, builtins);
    verify_after_pass(function, "color_buffers");
    crate::opt_soa_narrowing::narrow_slots(function);
    verify_after_pass(function, "narrow_slots");
    crate::opt_match_vectorize::vectorize_matches(function, builtins);
    verify_after_pass(function, "vectorize_matches");
    crate::opt_soa_layout::optimize_soa_layout(function);
    verify_after_pass(function, "optimize_soa_layout");
    crate::opt_morton::apply_morton(function);
    verify_after_pass(function, "apply_morton");
    crate::opt_cfg::eliminate_dead_code(function);
    verify_after_pass(function, "morton_dce");
    crate::opt_algebra_simd::lower_vector_simd(function);
    verify_after_pass(function, "lower_vector_simd");
}

pub fn defined_vreg(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::MulHigh { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::Select { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::ScanEq { dest, .. } => Some(*dest),
        MirInstr::Call { dest, .. } => *dest,
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::VectorBinary { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::VectorSimd { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => None,
    }
}
