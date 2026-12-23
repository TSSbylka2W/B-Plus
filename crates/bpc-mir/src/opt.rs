use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirProgram};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

pub use crate::opt_const::{const_instr, set_const};

pub fn optimize_program(program: &mut MirProgram) {
    let builtins: HashMap<FunctionId, BuiltinFunction> = program.builtins.iter().copied().collect();
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        optimize_function(function, &builtins);
    }
    crate::opt_inline::inline_program(program);
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        optimize_function(function, &builtins);
    }
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        crate::opt_algebra_simd::lower_vector_simd(function);
        verify_after_pass(function, "lower_vector_simd");
    }
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        crate::opt_prefetch::optimize_prefetch(function);
        verify_after_pass(function, "optimize_prefetch");
    }
    crate::opt_return_range::infer_return_ranges(program);
    crate::opt_string_free::free_strings(program);
    for function in &program.functions {
        if function.secret {
            continue;
        }
        verify_after_pass(function, "free_strings");
    }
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
    optimize_function_core(function, true);
}

#[cfg(test)]
pub fn optimize_function_before_stream_fusion(function: &mut MirFunction) {
    optimize_function_core(function, false);
}

fn optimize_function_core(function: &mut MirFunction, stream_fusion: bool) {
    crate::opt_const::fold_constants(function);
    verify_after_pass(function, "fold_constants");
    crate::opt_cfg::remove_unreachable(function);
    crate::opt_cast::lower_noop_casts(function);
    verify_after_pass(function, "lower_noop_casts");
    crate::opt_bitplane::fold_bitplane(function);
    verify_after_pass(function, "fold_bitplane");
    crate::opt_copy::propagate_copies(function);
    crate::opt_assign::coalesce_into_def(function);
    crate::opt_copy::coalesce_single_def_copies(function);
    crate::opt_slot_copy::forward_slot_copies(function);
    crate::opt_bce::eliminate_bounds_checks(function);
    verify_after_pass(function, "eliminate_bounds_checks");
    crate::opt_strength::reduce_strength(function);
    crate::opt_hensel::reduce_hensel(function);
    verify_after_pass(function, "reduce_hensel");
    crate::opt_hensel_div::reduce_hensel_divisibility(function);
    verify_after_pass(function, "reduce_hensel_divisibility");
    crate::opt_algebra::simplify_algebra(function);
    crate::opt_parity::simplify_parity_remainders(function);
    verify_after_pass(function, "simplify_parity_remainders");
    crate::opt_anf::simplify_anf(function);
    verify_after_pass(function, "simplify_anf");
    crate::opt_superopt::reduce_superopt(function);
    verify_after_pass(function, "reduce_superopt");
    crate::opt_egraph::reduce_egraph(function);
    verify_after_pass(function, "reduce_egraph");
    crate::opt_conv_fft::reduce_conv_fft(function);
    verify_after_pass(function, "reduce_conv_fft");
    crate::opt_dual_numbers::reduce_dual_products(function);
    verify_after_pass(function, "reduce_dual_products");
    crate::opt_bilinear::reduce_bilinear(function);
    verify_after_pass(function, "reduce_bilinear");
    crate::opt_egraph::reduce_egraph_light(function);
    verify_after_pass(function, "reduce_egraph_light");
    crate::opt_closed_form::reduce_closed_form(function);
    verify_after_pass(function, "reduce_closed_form");
    crate::opt_gosper::reduce_gosper(function);
    verify_after_pass(function, "reduce_gosper");
    crate::opt_branch::fold_proven_branches(function);
    crate::opt_cfg::remove_unreachable(function);
    crate::opt_lattice_flow::fold_lattice_branches(function);
    verify_after_pass(function, "fold_lattice_branches");
    crate::opt_cfg::remove_unreachable(function);
    crate::opt_select::select_diamonds(function);
    verify_after_pass(function, "select_diamonds");
    crate::opt_if_convert::convert_if_statements(function);
    verify_after_pass(function, "convert_if_statements");
    crate::opt_lut_synth::synthesize_luts(function);
    verify_after_pass(function, "synthesize_luts");
    crate::opt_select_div::specialize_select_divisions(function);
    crate::opt_chain::simplify_address_chains(function);
    crate::opt_mem::forward_memory(function);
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
    verify_after_pass(function, "eliminate_dead_stores");
}

fn optimize_function(function: &mut MirFunction, builtins: &HashMap<FunctionId, BuiltinFunction>) {
    optimize_function_before_polyhedral(function);
    crate::opt_tropical::reduce_tropical(function, builtins);
    verify_after_pass(function, "reduce_tropical");
    crate::opt_polyhedral::optimize_polyhedral(function);
    verify_after_pass(function, "optimize_polyhedral");
    let model = crate::opt_hw_model::HwModel::detect();
    if crate::opt_multiversion::split_loops(function, &model) {
        verify_after_pass(function, "split_loops");
    }
    crate::opt_memory_pack::optimize_memory_pack(function, builtins);
    verify_after_pass(function, "optimize_memory_pack");
    crate::opt_buffer_coloring::color_buffers(function, builtins);
    verify_after_pass(function, "color_buffers");
    crate::opt_soa_narrowing::narrow_slots(function);
    verify_after_pass(function, "narrow_slots");
    crate::opt_match_vectorize::vectorize_matches(function, builtins);
    verify_after_pass(function, "vectorize_matches");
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
