#![forbid(unsafe_code)]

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
#[cfg(test)]
mod opt_buffer_coloring_tests;
mod opt_cast;
mod opt_cfg;
mod opt_chain;
mod opt_closed_form;
mod opt_closed_form_body;
mod opt_closed_form_emit;
mod opt_const;
mod opt_contraction;
mod opt_contraction_addr;
#[cfg(test)]
mod opt_contraction_tests;
mod opt_conv_fft;
mod opt_conv_fft_build;
mod opt_conv_fft_emit;
mod opt_conv_fft_match;
mod opt_conv_fft_sites;
mod opt_copy;
mod opt_copy_loop;
#[cfg(test)]
mod opt_copy_loop_tests;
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
#[cfg(test)]
mod opt_egraph_global_tests;
mod opt_egraph_plan;
mod opt_egraph_rules;
mod opt_egraph_rules_ops;
#[cfg(test)]
mod opt_experimental_support;
mod opt_galois;
#[cfg(test)]
mod opt_galois_conn;
#[cfg(test)]
mod opt_galois_tests;
mod opt_galois_widen;
mod opt_gosper;
mod opt_gosper_build;
mod opt_gosper_emit;
mod opt_gosper_limit;
mod opt_gosper_match;
#[cfg(test)]
mod opt_gosper_tests;
mod opt_hensel;
mod opt_hensel_div;
mod opt_hw_model;
mod opt_hw_plan;
mod opt_if_convert;
mod opt_inline;
mod opt_inline_remap;
mod opt_inline_remap_tail;
mod opt_lattice;
mod opt_lattice_bits;
mod opt_lattice_flow;
mod opt_lattice_ops;
mod opt_lattice_transfer;
mod opt_licm;
mod opt_loop;
mod opt_lut_synth;
mod opt_lut_synth_emit;
mod opt_match_vectorize;
#[cfg(test)]
mod opt_match_vectorize_tests;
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
#[cfg(test)]
mod opt_monoid_tests;
mod opt_morton;
mod opt_morton_bits;
mod opt_morton_plan;
mod opt_morton_query;
mod opt_morton_scan;
mod opt_morton_scan_walk;
mod opt_multiversion;
mod opt_multiversion_remap;
mod opt_parity;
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
mod opt_sat;
#[cfg(test)]
mod opt_sat_egraph_tests;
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
mod opt_soa_narrowing;
#[cfg(test)]
mod opt_soa_narrowing_tests;
mod opt_sparse;
mod opt_sparse_ops;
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
#[cfg(test)]
mod opt_tiling;
#[cfg(test)]
mod opt_tiling_loops;
mod opt_tropical;
#[cfg(test)]
mod opt_tropical_conv_dual_tests;
mod opt_tropical_select;
#[cfg(test)]
mod opt_tropical_select_tests;
mod opt_unique_reuse;
mod verify;
mod verify_checks;

#[cfg(test)]
mod mir_tests;
#[cfg(test)]
mod opt_algebra_simd_tests;
#[cfg(test)]
mod opt_bilinear_tests;
#[cfg(test)]
mod opt_bitplane_tests;
#[cfg(test)]
mod opt_ctfe_tests;
#[cfg(test)]
mod opt_fuzz_gen;
#[cfg(test)]
mod opt_fuzz_ops;
#[cfg(test)]
mod opt_fuzz_shrink;
#[cfg(test)]
mod opt_fuzz_tests;
#[cfg(test)]
mod opt_hensel_anf_tests;
#[cfg(test)]
mod opt_hw_plan_tests;
#[cfg(test)]
mod opt_if_convert_tests;
#[cfg(test)]
mod opt_inline_tests;
#[cfg(test)]
mod opt_lattice_tests;
#[cfg(test)]
mod opt_memory_lut_tests;
#[cfg(test)]
mod opt_morton_tests;
#[cfg(test)]
mod opt_parity_tests;
#[cfg(test)]
mod opt_polyhedral_eval_tests;
#[cfg(test)]
mod opt_polyhedral_extra_tests;
#[cfg(test)]
mod opt_polyhedral_gate_tests;
#[cfg(test)]
mod opt_polyhedral_model_tests;
#[cfg(test)]
mod opt_polyhedral_tests;
#[cfg(test)]
mod opt_prefetch_tests;
#[cfg(test)]
mod opt_qualifier_tests;
#[cfg(test)]
mod opt_select_tests;
#[cfg(test)]
mod opt_stage5_fixtures;
#[cfg(test)]
mod opt_stage5_range_tests;
#[cfg(test)]
mod opt_stage5_tests;
#[cfg(test)]
mod opt_stream_fusion_tests;
#[cfg(test)]
mod opt_tests;
#[cfg(test)]
mod opt_tiling_tests;

pub use error::MirError;
pub use ids::{MirBlockId, MirSlotId, MirVReg};
pub use ir::{
    MirBlock, MirConst, MirFunction, MirGlobal, MirInstr, MirProgram, MirSlot, MirTerminator,
    MirVRegInfo, VectorSimdKind,
};
pub use lower::lower_program;
pub use opt::optimize_program;
pub use opt_range::{
    CallContext, Range, nonnegative_positions, position_ranges, position_ranges_with,
};
pub use opt_report::{InstrFacts, range_facts, range_facts_with};
pub use verify::verify_program;
