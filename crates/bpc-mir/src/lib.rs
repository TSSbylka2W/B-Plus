#![forbid(unsafe_code)]

mod clobber;
mod debug_info;
mod dry_run;
mod error;
mod ids;
mod ir;
mod lower;
mod opt;
mod opt_algebra;
mod opt_algebra_simd;
mod opt_anf;
mod opt_anf_emit;
mod opt_anf_poly;
mod opt_assign;
mod opt_bce;
mod opt_bce_refine;
mod opt_bilinear;
mod opt_bilinear_emit;
mod opt_bilinear_match;
mod opt_bitplane;
mod opt_bitplane_mem;
mod opt_bitplane_order;
mod opt_bitplane_sym;
mod opt_bitplane_vec;
mod opt_branch;
mod opt_buffer_coloring;
mod opt_cast;
mod opt_cfg;
mod opt_cfg_thread;
mod opt_chain;
mod opt_closed_form;
mod opt_closed_form_body;
mod opt_closed_form_emit;
mod opt_const;
mod opt_contraction;
mod opt_contraction_addr;
mod opt_conv_fft;
mod opt_conv_fft_build;
mod opt_conv_fft_emit;
mod opt_conv_fft_match;
mod opt_conv_fft_sites;
mod opt_copy;
mod opt_copy_loop;
mod opt_counts;
mod opt_ctfe;
mod opt_ctfe_exec;
mod opt_ctfe_mem;
mod opt_dom;
mod opt_dse;
mod opt_dual_numbers;
mod opt_egraph;
mod opt_egraph_core;
mod opt_egraph_cost;
mod opt_egraph_emit;
mod opt_egraph_global;
mod opt_egraph_plan;
mod opt_egraph_rules;
mod opt_egraph_rules_ops;
#[cfg(test)]
mod opt_galois;
mod opt_galois_sparse;
mod opt_galois_widen;
mod opt_gosper;
mod opt_gosper_build;
mod opt_gosper_emit;
mod opt_gosper_limit;
mod opt_gosper_match;
mod opt_granlund;
mod opt_granlund_emit;
mod opt_hensel;
mod opt_hensel_div;
mod opt_hetero;
mod opt_hetero_plan;
mod opt_hw_model;
mod opt_hw_plan;
mod opt_if_convert;
mod opt_inline;
mod opt_inline_policy;
mod opt_inline_remap;
mod opt_inline_remap_tail;
mod opt_lattice;
mod opt_lattice_bits;
mod opt_lattice_flow;
mod opt_lattice_ops;
mod opt_lattice_sparse;
mod opt_licm;
mod opt_loop;
mod opt_lut_synth;
mod opt_lut_synth_emit;
mod opt_match_vectorize;
mod opt_mem;
mod opt_memory_pack;
mod opt_memory_pack_addr;
mod opt_memory_pack_color;
mod opt_memory_pack_heap;
mod opt_memory_pack_hot;
mod opt_memory_pack_live;
mod opt_memory_pack_rewrite;
mod opt_memory_pack_scan;
mod opt_memory_pack_slots;
mod opt_monoid;
mod opt_monoid_apply;
mod opt_monoid_clone;
mod opt_monoid_match;
mod opt_monoid_rules;
mod opt_monoid_scan;
mod opt_morton;
mod opt_morton_bits;
mod opt_morton_linear;
mod opt_morton_plan;
mod opt_morton_query;
mod opt_morton_scan;
mod opt_morton_scan_walk;
mod opt_multiversion;
mod opt_multiversion_emit;
mod opt_multiversion_remap;
mod opt_multiversion_rules;
mod opt_multiversion_shape;
mod opt_parity;
mod opt_partial_eval;
mod opt_partial_eval_clone;
mod opt_options; mod opt_scope; mod opt_device; mod opt_pack_scalars; mod opt_speculate;
mod opt_pgo;
mod opt_polyhedral;
mod opt_polyhedral_affine;
mod opt_polyhedral_body;
mod opt_polyhedral_cache;
mod opt_polyhedral_dep;
mod opt_polyhedral_emit;
mod opt_polyhedral_env;
mod opt_polyhedral_fm;
mod opt_polyhedral_fusion;
mod opt_polyhedral_interchange;
mod opt_polyhedral_nd;
mod opt_polyhedral_nest;
mod opt_polyhedral_pure;
mod opt_polyhedral_skew;
mod opt_polyhedral_structure;
mod opt_polyhedral_structure_check;
mod opt_polyhedral_tiling;
mod opt_polyhedral_wavefront;
mod opt_polyhedral_wavefront_emit;
mod opt_polyhedral_wavefront_live;
mod opt_prefetch;
mod opt_prefetch_emit;
mod opt_qualifier_facts;
mod opt_range;
mod opt_range_ops;
mod opt_report;
mod opt_return_range;
mod opt_return_regs;
mod opt_roofline;
mod opt_sat;
mod opt_select;
mod opt_select_apply;
mod opt_select_div;
mod opt_select_scan;
mod opt_select_view;
mod opt_simplify;
mod opt_slot_analysis;
mod opt_slot_copy;
mod opt_slot_copy_base;
mod opt_slot_range;
mod opt_soa_addr;
mod opt_soa_fields;
mod opt_soa_init;
mod opt_soa_layout;
mod opt_soa_model;
mod opt_soa_narrowing;
mod opt_soa_scan;
mod opt_soa_zero;
mod opt_soa_zero_ranges;
mod opt_sparse;
mod opt_sparse_ops;
mod opt_store_select;
mod opt_stream_fusion;
mod opt_stream_fusion_apply;
mod opt_stream_fusion_loops;
mod opt_stream_fusion_mem;
mod opt_stream_fusion_ops;
mod opt_stream_fusion_plan;
mod opt_strength;
mod opt_string_apply;
mod opt_string_cfg;
mod opt_string_escape;
mod opt_string_free;
mod opt_string_fresh;
mod opt_string_live;
mod opt_superopt;
mod opt_superopt_cone;
mod opt_superopt_emit;
mod opt_synth_bridge;
mod opt_synth_expr;
mod opt_synth_facts;
mod opt_telemetry;
mod opt_tropical;
mod opt_tropical_select;
mod opt_unique_reuse;
mod opt_unroll; mod opt_vectorize;
mod opt_vectorize_body;
mod opt_vectorize_body_mem;
mod opt_vectorize_body_vec;
mod opt_vectorize_emit;
mod opt_vectorize_finish;
mod opt_vectorize_header;
mod opt_vectorize_reduce;
mod opt_vectorize_shape;
mod opt_vectorize_splat;
mod opt_vectorize_state;
mod opt_whole_apply;
mod opt_whole_clone;
mod opt_whole_consts;
mod opt_whole_program;
mod opt_whole_sites;
mod proof_cert;
mod proof_check;
mod smt_bv;
mod smt_bv_arith;
mod smt_bv_bits;
mod smt_bv_div;
mod smt_bv_mulhigh;
mod smt_bv_shift;
mod smt_cnf;
mod smt_sat;
mod smt_sat_learn;
mod gpu_affine;
mod gpu_call;
mod gpu_cfg;
mod gpu_race;
mod gpu_uniform;
mod gpu_verify;
mod verify;
mod verify_cfg;
mod verify_checks;
mod verify_dual;
mod verify_dual_rules;
mod verify_linear;
mod verify_memory;
mod verify_memory_geom;
mod verify_resources;
mod verify_system;
mod verify_symbolic;
mod verify_symbolic_exec;
mod verify_taint;
mod verify_tv;
mod verify_xray;

pub use clobber::{ClobberMask, caller_saved_mask, division_mask};
pub use debug_info::{MirDebugFunction, MirDebugMap};
pub use dry_run::{DryRunFinding, DryRunKind, dry_run_findings};
pub use error::MirError;
pub use ids::{MirBlockId, MirSlotId, MirVReg};
pub use ir::{
    MirBlock, MirConst, MirFunction, MirGlobal, MirInstr, MirProgram, MirSlot, MirTerminator,
    MirVRegInfo, VectorSimdKind,
};
pub use lower::{lower_program, lower_program_with_debug};
pub use opt::{
    optimize_program, optimize_program_with_granlund, optimize_program_with_options,
    optimize_program_with_profile, optimize_program_with_scope,
};
pub use opt_options::{OptimizeOptions, PhaseOrder}; pub use opt_scope::{BlockPolicy, ScopePolicy}; pub use opt_device::{TargetDevice, estimate_route, pcie_transfer_ms, route_loop}; pub use opt_pgo::{load_profile, Profile}; pub use opt_loop::{find_loops, Loop};
pub use opt_granlund::{DivisionPlan, OperandKind, plan_division, reduce_granlund}; pub use opt_bce::eliminate_bounds_checks_proved;
pub use opt_range::{
    CallContext, Range, nonnegative_positions, position_ranges, position_ranges_with,
};
pub use proof_cert::{BoundsProof, DisjointProof, ProofCertificate}; pub use proof_check::{ProofError, check_bounds, check_disjoint}; pub use opt_report::{InstrFacts, range_facts, range_facts_with};
pub use opt_roofline::{
    BoundVerdict, RooflineModel, RooflinePoint, RooflineReport, analyze_roofline, evaluate_roofline,
};
pub use opt_telemetry::{
    OptReport, PassStats, record_applied, record_failure, record_roofline, record_run, record_skip,
    reset_opt_report, take_opt_report,
};
pub use verify::verify_program;
pub use verify_cfg::{cfg_isomorphic, verify_cfg_transition};
pub use verify_dual::{BOUNDARY_CORPUS, Dual, DualExpr, DualRule, verify_rules};
pub use verify_linear::verify_linear;
pub use verify_resources::{
    FunctionResources, LoopResources, ProgramResources, arithmetic_intensity,
    collect_program_resources, compute_operation_count, verify_resource_transition,
};
pub use verify_system::{Axis, AxisFinding, AxisReport, SystemReport, verify_program_axes};
pub use verify_taint::Mask256;
pub use verify_symbolic::{SymbolicOutcome, prove_bv_equal, prove_equivalent};
pub use verify_tv::{TranslationReport, TvMismatch, validate_translation};
pub mod symbolic {
    pub use crate::smt_bv::{Arena, Bv, Lit};
}

#[cfg(test)]
mod test_modules;
#[cfg(test)]
mod verify_system_tests;
#[cfg(test)]
pub(crate) use test_modules::{
    opt_experimental_support, opt_fuzz_gen, opt_fuzz_ops, opt_fuzz_tests, opt_galois_conn,
    opt_polyhedral_eval_tests, opt_stage5_fixtures, opt_stage5_tests, opt_tiling, opt_tiling_loops,
    opt_tiling_tests,
};
